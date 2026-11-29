//! Slots.
//!
//! Adding, editing and deleting the slots of the active profile.

use nirvana_entity::{publish_entry, slot, ticket};
use sea_orm::{ActiveModelTrait, EntityTrait, QueryFilter, SelectExt, Set, TransactionTrait};

use crate::domain::{Slot, StopChange};
use crate::errors::{DomainError, NirvanaError};
use crate::service::Nirvana;
use crate::service::publish::stuck_before;
use crate::service::tracking::{mark_worked, reject_future_time};

impl Nirvana {
    /// Adds a slot on the ticket `key` of the active profile from
    /// `started_at` to `stopped_at`. The ticket is resolved like in
    /// [`Nirvana::start_slot`].
    ///
    /// # Errors
    ///
    /// Returns an error if `stopped_at` is in the future or not after
    /// `started_at`, no profile is active, the config is unavailable, the
    /// connection does not exist, more than one stored ticket matches, the
    /// ticket cannot be loaded, the slot overlaps another slot or a database
    /// query fails.
    pub async fn add_slot(
        &self,
        key: &str,
        started_at: i64,
        stopped_at: i64,
        connection: Option<&str>,
    ) -> Result<Slot, NirvanaError> {
        reject_future_time(stopped_at)?;
        if stopped_at <= started_at {
            return Err(DomainError::InvalidTimeRange.into());
        }
        let profile = self.find_active_profile().await?;
        let ticket = self
            .find_or_load_ticket(profile.id, key, connection)
            .await?;

        let txn = self.db.begin().await?;
        if slot::Entity::find_in_range(profile.id, started_at, Some(stopped_at))
            .exists(&txn)
            .await?
        {
            return Err(DomainError::SlotOverlap.into());
        }
        let model = slot::ActiveModel {
            ticket_id: Set(ticket.id),
            profile_id: Set(profile.id),
            started_at: Set(started_at),
            stopped_at: Set(Some(stopped_at)),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        let ticket = mark_worked(&txn, ticket, started_at).await?;
        txn.commit().await?;
        self.notify().await;
        Ok(Slot { model, ticket })
    }

    /// Edits the slot `id` of the active profile and returns it with its
    /// ticket. `key` moves the slot to that ticket, resolved like in
    /// [`Nirvana::start_slot`]. `stopped_at` changes the stop as
    /// described in [`StopChange`], from the new or the current start.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the connection does not exist, more than one stored ticket matches,
    /// the ticket cannot be loaded, the slot does not exist, is published or
    /// is being published, the ticket changes on a slot that failed to
    /// publish, a time is in the future, the stop is not after the start, another
    /// slot is running when reopening, the slot overlaps another slot or a
    /// database query fails.
    pub async fn edit_slot(
        &self,
        id: i64,
        key: Option<&str>,
        connection: Option<&str>,
        started_at: Option<i64>,
        stopped_at: StopChange,
    ) -> Result<Slot, NirvanaError> {
        let profile = self.find_active_profile().await?;
        let ticket = match key {
            Some(key) => Some(
                self.find_or_load_ticket(profile.id, key, connection)
                    .await?,
            ),
            None => None,
        };

        let txn = self.db.begin().await?;
        let Some((model, current_ticket)) = slot::Entity::find_by_id(id)
            .filter(slot::COLUMN.profile_id.eq(profile.id))
            .find_also_related(ticket::Entity)
            .one(&txn)
            .await?
        else {
            return Err(DomainError::SlotNotFound(id).into());
        };
        let entries = publish_entry::Entity::find()
            .filter(publish_entry::COLUMN.slot_id.eq(id))
            .all(&txn)
            .await?;
        if entries.iter().any(|entry| entry.published_at.is_some()) {
            return Err(DomainError::SlotAlreadyPublished.into());
        }
        if entries.iter().any(publish_entry::Model::is_pending) {
            return Err(DomainError::SlotBeingPublished.into());
        }
        if !entries.is_empty()
            && ticket
                .as_ref()
                .is_some_and(|ticket| ticket.id != model.ticket_id)
        {
            return Err(DomainError::SlotTicketLocked.into());
        }
        let ticket = ticket
            .or(current_ticket)
            .ok_or(DomainError::TicketIdNotFound(model.ticket_id))?;

        let started_at = started_at.unwrap_or(model.started_at);
        let stopped_at = match stopped_at {
            StopChange::Keep => model.stopped_at,
            StopChange::Clear => None,
            StopChange::At(stopped_at) => Some(stopped_at),
            StopChange::After(duration) => Some(started_at.saturating_add(duration)),
        };
        reject_future_time(stopped_at.unwrap_or(started_at))?;
        if stopped_at.is_some_and(|stopped_at| stopped_at <= started_at) {
            return Err(DomainError::InvalidTimeRange.into());
        }
        if model.stopped_at.is_some()
            && stopped_at.is_none()
            && slot::Entity::find_running(profile.id).exists(&txn).await?
        {
            return Err(DomainError::AlreadyTracking.into());
        }
        if slot::Entity::find_in_range(profile.id, started_at, stopped_at)
            .filter(slot::COLUMN.id.ne(id))
            .exists(&txn)
            .await?
        {
            return Err(DomainError::SlotOverlap.into());
        }

        let mut model: slot::ActiveModel = model.into();
        model.ticket_id = Set(ticket.id);
        model.started_at = Set(started_at);
        model.stopped_at = Set(stopped_at);
        let model = model.update(&txn).await?;
        let ticket = mark_worked(&txn, ticket, started_at).await?;
        txn.commit().await?;
        self.notify().await;
        Ok(Slot { model, ticket })
    }

    /// Deletes the slot `id` of the active profile with its publish entries.
    /// A slot with only stuck pending entries can be deleted.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the slot is being published, does not exist or a database query fails.
    pub async fn delete_slot(&self, id: i64) -> Result<(), NirvanaError> {
        let profile = self.find_active_profile().await?;
        let txn = self.db.begin().await?;
        if publish_entry::Entity::find()
            .filter(publish_entry::COLUMN.slot_id.eq(id))
            .filter(publish_entry::Entity::pending())
            .filter(publish_entry::COLUMN.claimed_at.gte(stuck_before()))
            .exists(&txn)
            .await?
        {
            return Err(DomainError::SlotBeingPublished.into());
        }
        let result = slot::Entity::delete_many()
            .filter(slot::COLUMN.id.eq(id))
            .filter(slot::COLUMN.profile_id.eq(profile.id))
            .exec(&txn)
            .await?;
        if result.rows_affected == 0 {
            return Err(DomainError::SlotNotFound(id).into());
        }
        txn.commit().await?;
        self.notify().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use sea_orm::PaginatorTrait;

    use super::*;
    use crate::domain::SlotTarget;
    use crate::service::test_service::TestConnection::Linear;
    use crate::service::test_service::TestService;

    /// Returns a service with the connection "Test Linear" and its tickets
    /// "NIR-1" and "NIR-2".
    async fn setup() -> (TestService, [ticket::Model; 2]) {
        let mut service = TestService::new(&[Linear]).await;
        service.use_connection(Some(Linear));
        let tickets = [
            service.seed_ticket("NIR-1", "Add export", 0, 0).await,
            service.seed_ticket("NIR-2", "Fix login", 0, 0).await,
        ];
        (service, tickets)
    }

    #[tokio::test]
    async fn add_slot_adds_closed_slot() {
        let (service, [stored, _]) = setup().await;
        let now = Utc::now().timestamp();

        let Slot { model, ticket } = service
            .add_slot("NIR-1", now - 3600, now - 1800, None)
            .await
            .unwrap();

        assert_eq!(model.ticket_id, stored.id);
        assert_eq!(model.started_at, now - 3600);
        assert_eq!(model.stopped_at, Some(now - 1800));
        assert_eq!(ticket.last_worked_at, now - 3600);
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [model]);
    }

    #[tokio::test]
    async fn add_slot_rejects_overlap_with_closed_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let closed = service
            .seed_slot(&ticket, now - 3600, Some(now - 1800))
            .await;

        for (started_at, stopped_at) in [
            (now - 4000, now - 3000),
            (now - 3000, now - 2000),
            (now - 2000, now - 1000),
            (now - 4000, now - 1000),
        ] {
            let err = service
                .add_slot("NIR-1", started_at, stopped_at, None)
                .await
                .unwrap_err();
            assert!(matches!(
                err,
                NirvanaError::Domain(DomainError::SlotOverlap)
            ));
        }
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [closed]);
    }

    #[tokio::test]
    async fn add_slot_rejects_overlap_with_running_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let running = service.seed_slot(&ticket, now - 1800, None).await;

        let err = service
            .add_slot("NIR-1", now - 900, now - 600, None)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotOverlap)
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [running]);
    }

    #[tokio::test]
    async fn add_slot_accepts_adjacent_slots() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        service
            .seed_slot(&ticket, now - 3600, Some(now - 2400))
            .await;
        service.seed_slot(&ticket, now - 1200, None).await;

        service
            .add_slot("NIR-1", now - 2400, now - 1200, None)
            .await
            .unwrap();

        assert_eq!(slot::Entity::find().count(&service.db).await.unwrap(), 3);
    }

    #[tokio::test]
    async fn add_slot_rejects_future_stop() {
        let (service, _) = setup().await;
        let now = Utc::now().timestamp();

        let err = service
            .add_slot("NIR-1", now - 600, now + 60, None)
            .await
            .unwrap_err();

        assert!(matches!(err, NirvanaError::Domain(DomainError::FutureTime)));
        assert_eq!(slot::Entity::find().count(&service.db).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn add_slot_rejects_stop_not_after_start() {
        let (service, _) = setup().await;
        let now = Utc::now().timestamp();

        for stopped_at in [now - 1200, now - 600] {
            let err = service
                .add_slot("NIR-1", now - 600, stopped_at, None)
                .await
                .unwrap_err();
            assert!(matches!(
                err,
                NirvanaError::Domain(DomainError::InvalidTimeRange)
            ));
        }
        assert_eq!(slot::Entity::find().count(&service.db).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn add_slot_rejects_ambiguous_key_without_connection() {
        let (mut service, [connected, _]) = setup().await;
        service.use_connection(None);
        service.seed_ticket("NIR-1", "Add export", 0, 0).await;
        let now = Utc::now().timestamp();

        let err = service
            .add_slot("NIR-1", now - 600, now - 300, None)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::AmbiguousTicket(key, _)) if key == "NIR-1"
        ));

        let slot = service
            .add_slot("NIR-1", now - 600, now - 300, Some(Linear.name()))
            .await
            .unwrap();
        assert_eq!(slot.ticket.id, connected.id);
    }

    #[tokio::test]
    async fn add_slot_keeps_later_last_worked_at() {
        let (service, _) = setup().await;
        let now = Utc::now().timestamp();
        service
            .add_slot("NIR-1", now - 600, now - 300, None)
            .await
            .unwrap();

        let slot = service
            .add_slot("NIR-1", now - 3600, now - 1800, None)
            .await
            .unwrap();

        assert_eq!(slot.ticket.last_worked_at, now - 600);
        let ticket = ticket::Entity::find_by_id(slot.ticket.id)
            .one(&service.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ticket.last_worked_at, now - 600);
    }

    #[tokio::test]
    async fn edit_slot_edits_times_and_ticket() {
        let (service, [previous, next]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&previous, now - 3600, Some(now - 1800))
            .await;

        let Slot { model, ticket } = service
            .edit_slot(
                slot.id,
                Some("NIR-2"),
                None,
                Some(now - 1200),
                StopChange::At(now - 600),
            )
            .await
            .unwrap();

        assert_eq!(model.id, slot.id);
        assert_eq!(model.ticket_id, next.id);
        assert_eq!(model.started_at, now - 1200);
        assert_eq!(model.stopped_at, Some(now - 600));
        assert_eq!(ticket.id, next.id);
        assert_eq!(ticket.last_worked_at, now - 1200);
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [model]);
    }

    #[tokio::test]
    async fn edit_slot_keeps_fields_that_are_not_edited() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 3600, Some(now - 1800))
            .await;

        let edited = service
            .edit_slot(slot.id, None, None, Some(now - 2400), StopChange::Keep)
            .await
            .unwrap();

        assert_eq!(edited.model.ticket_id, ticket.id);
        assert_eq!(edited.model.started_at, now - 2400);
        assert_eq!(edited.model.stopped_at, Some(now - 1800));
    }

    #[tokio::test]
    async fn edit_slot_rejects_slot_being_published() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service
            .seed_publish_entry(&slot, Linear, None, None, now)
            .await;

        let err = service
            .edit_slot(slot.id, None, None, Some(now - 900), StopChange::Keep)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotBeingPublished)
        ));
    }

    #[tokio::test]
    async fn edit_slot_keeps_ticket_of_failed_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service
            .seed_publish_entry(&slot, Linear, None, Some("error"), now)
            .await;

        let err = service
            .edit_slot(slot.id, Some("NIR-2"), None, None, StopChange::Keep)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotTicketLocked)
        ));

        let edited = service
            .edit_slot(
                slot.id,
                Some("NIR-1"),
                None,
                Some(now - 900),
                StopChange::Keep,
            )
            .await
            .unwrap();
        assert_eq!(edited.model.ticket_id, ticket.id);
        assert_eq!(edited.model.started_at, now - 900);
    }

    #[tokio::test]
    async fn edit_slot_rejects_published_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service
            .seed_publish_entry(&slot, Linear, Some(now), None, now)
            .await;

        let err = service
            .edit_slot(slot.id, None, None, Some(now - 900), StopChange::Keep)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotAlreadyPublished)
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot]);
    }

    #[tokio::test]
    async fn edit_slot_rejects_unknown_slot_and_slot_of_other_profile() {
        let (mut service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;

        let err = service
            .edit_slot(slot.id + 1, None, None, None, StopChange::Clear)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotNotFound(id)) if id == slot.id + 1
        ));

        service.use_profile("work").await;
        let err = service
            .edit_slot(slot.id, None, None, None, StopChange::Clear)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotNotFound(id)) if id == slot.id
        ));
    }

    #[tokio::test]
    async fn edit_slot_stops_after_duration() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 3600, Some(now - 3000))
            .await;

        let Slot { model, .. } = service
            .edit_slot(slot.id, None, None, None, StopChange::After(1200))
            .await
            .unwrap();
        assert_eq!(model.started_at, now - 3600);
        assert_eq!(model.stopped_at, Some(now - 2400));

        let Slot { model, .. } = service
            .edit_slot(
                slot.id,
                None,
                None,
                Some(now - 1800),
                StopChange::After(600),
            )
            .await
            .unwrap();
        assert_eq!(model.started_at, now - 1800);
        assert_eq!(model.stopped_at, Some(now - 1200));
    }

    #[tokio::test]
    async fn edit_slot_rejects_invalid_and_future_range() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;

        for stopped_at in [
            StopChange::At(now - 1200),
            StopChange::At(now - 1800),
            StopChange::After(0),
            StopChange::After(-60),
        ] {
            let err = service
                .edit_slot(slot.id, None, None, None, stopped_at)
                .await
                .unwrap_err();
            assert!(matches!(
                err,
                NirvanaError::Domain(DomainError::InvalidTimeRange)
            ));
        }
        for (started_at, stopped_at) in [
            (None, StopChange::At(now + 60)),
            (Some(now + 60), StopChange::Clear),
            (None, StopChange::After(1260)),
            (None, StopChange::After(i64::MAX)),
        ] {
            let err = service
                .edit_slot(slot.id, None, None, started_at, stopped_at)
                .await
                .unwrap_err();
            assert!(matches!(err, NirvanaError::Domain(DomainError::FutureTime)));
        }
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot]);
    }

    #[tokio::test]
    async fn edit_slot_rejects_overlap() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let first = service
            .seed_slot(&ticket, now - 3600, Some(now - 2400))
            .await;
        let second = service
            .seed_slot(&ticket, now - 1800, Some(now - 1200))
            .await;
        let running = service.seed_slot(&ticket, now - 600, None).await;

        for (started_at, stopped_at) in [
            (Some(now - 3000), StopChange::Keep),
            (None, StopChange::At(now - 300)),
        ] {
            let err = service
                .edit_slot(second.id, None, None, started_at, stopped_at)
                .await
                .unwrap_err();
            assert!(matches!(
                err,
                NirvanaError::Domain(DomainError::SlotOverlap)
            ));
        }
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [first, second, running]);
    }

    #[tokio::test]
    async fn edit_slot_moves_its_own_edges() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        service
            .seed_slot(&ticket, now - 3600, Some(now - 2400))
            .await;
        let slot = service
            .seed_slot(&ticket, now - 1800, Some(now - 1200))
            .await;
        service.seed_slot(&ticket, now - 600, None).await;

        let edited = service
            .edit_slot(
                slot.id,
                None,
                None,
                Some(now - 2400),
                StopChange::At(now - 600),
            )
            .await
            .unwrap();

        assert_eq!(edited.model.started_at, now - 2400);
        assert_eq!(edited.model.stopped_at, Some(now - 600));
    }

    #[tokio::test]
    async fn edit_slot_keeps_running_slot_running() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let running = service.seed_slot(&ticket, now - 600, None).await;

        let edited = service
            .edit_slot(running.id, None, None, Some(now - 1200), StopChange::Keep)
            .await
            .unwrap();

        assert_eq!(edited.model.started_at, now - 1200);
        assert_eq!(edited.model.stopped_at, None);
        assert_eq!(
            service.running_slot().await.unwrap().unwrap().slot.model,
            edited.model
        );
    }

    #[tokio::test]
    async fn edit_slot_reopens_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        assert!(service.running_slot().await.unwrap().is_none());

        let edited = service
            .edit_slot(slot.id, None, None, None, StopChange::Clear)
            .await
            .unwrap();

        assert_eq!(edited.model.stopped_at, None);
        assert_eq!(
            service.running_slot().await.unwrap().unwrap().slot.model,
            edited.model
        );
    }

    #[tokio::test]
    async fn edit_slot_rejects_reopen_while_tracking() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 900))
            .await;
        let running = service.seed_slot(&ticket, now - 600, None).await;

        let err = service
            .edit_slot(slot.id, None, None, None, StopChange::Clear)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::AlreadyTracking)
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot, running]);
    }

    #[tokio::test]
    async fn edit_slot_rejects_reopen_before_later_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 900))
            .await;
        let later = service.seed_slot(&ticket, now - 600, Some(now - 300)).await;

        let err = service
            .edit_slot(slot.id, None, None, None, StopChange::Clear)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotOverlap)
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot, later]);
    }

    #[tokio::test]
    async fn delete_slot_rejects_slot_being_published() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service
            .seed_publish_entry(&slot, Linear, None, None, now)
            .await;

        let err = service.delete_slot(slot.id).await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotBeingPublished)
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot]);
    }

    #[tokio::test]
    async fn delete_slot_deletes_stuck_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service
            .seed_publish_entry(&slot, Linear, None, None, stuck_before() - 1)
            .await;

        service.delete_slot(slot.id).await.unwrap();

        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert!(slots.is_empty());
        let entries = publish_entry::Entity::find()
            .all(&service.db)
            .await
            .unwrap();
        assert!(entries.is_empty());
    }

    #[tokio::test]
    async fn delete_slot_deletes_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let deleted = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        let kept = service.seed_slot(&ticket, now - 600, None).await;

        service.delete_slot(deleted.id).await.unwrap();

        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [kept]);
    }

    #[tokio::test]
    async fn delete_slot_deletes_running_slot_found_at_time() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let stopped = service
            .seed_slot(&ticket, now - 1200, Some(now - 600))
            .await;
        service.seed_slot(&ticket, now - 600, None).await;

        let (found, _) = service.get_slot(SlotTarget::At(now - 60)).await.unwrap();
        service.delete_slot(found.model.id).await.unwrap();

        assert!(service.running_slot().await.unwrap().is_none());
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [stopped]);
    }

    #[tokio::test]
    async fn delete_slot_deletes_publish_entries() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let deleted = service
            .seed_slot(&ticket, now - 1200, Some(now - 900))
            .await;
        let kept = service.seed_slot(&ticket, now - 600, Some(now - 300)).await;
        service
            .seed_publish_entry(&deleted, Linear, Some(now), None, now)
            .await;
        let kept_entry = service
            .seed_publish_entry(&kept, Linear, Some(now), None, now)
            .await;

        service.delete_slot(deleted.id).await.unwrap();

        let entries = publish_entry::Entity::find()
            .all(&service.db)
            .await
            .unwrap();
        assert_eq!(entries, [kept_entry]);
    }

    #[tokio::test]
    async fn delete_slot_rejects_unknown_slot() {
        let (service, [ticket, _]) = setup().await;
        let now = Utc::now().timestamp();
        let slot = service.seed_slot(&ticket, now - 600, Some(now - 300)).await;

        let err = service.delete_slot(slot.id + 1).await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::SlotNotFound(id)) if id == slot.id + 1
        ));
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(slots, [slot]);
    }
}
