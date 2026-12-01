import { request } from "/api.js";

const PREFIX = "/timesheet/";
const VIEWS = ["day", "week", "month"];

/** The layouts of the day view, saved in this browser under `LAYOUT`. */
const LAYOUTS = ["timeline", "list"];
const LAYOUT = "nirvana.dayLayout";

/** The first and the last minute of the day timeline. */
const DAY_START = 0;
const DAY_END = 24 * 60;

/** The hour the day timeline opens at when the day has no earlier slots. */
const OPENING_HOUR = 8;

/** The expected work of a day, fixed until profile settings exist. */
const EXPECTED_SECONDS = 8 * 60 * 60;

/** The shortest untracked time between slots of a day that counts as a gap. */
const GAP_SECONDS = 15 * 60;

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

function pad(number) {
  return String(number).padStart(2, "0");
}

/** Formats the local day of `date` as `YYYY-MM-DD`. */
function isoDate(date) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** Returns the local midnight of `text` (`YYYY-MM-DD`), or null when it is not a date. */
function parseDate(text) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text ?? "");
  if (match === null) {
    return null;
  }
  const [year, month, day] = match.slice(1).map(Number);
  const date = new Date(year, month - 1, day);
  return isoDate(date) === text ? date : null;
}

const TIME = /^(\d{1,2}):(\d{2})$/;

/** Returns the minutes after midnight of `text` (`hh:mm`), or null when it is not a time. */
function parseTime(text) {
  const match = TIME.exec(text.trim());
  if (match === null) {
    return null;
  }
  const [hours, minutes] = match.slice(1).map(Number);
  return hours < 24 && minutes < 60 ? hours * 60 + minutes : null;
}

/**
 * Returns the seconds of `text` in hours, minutes and seconds, e.g.
 * `1h 3m 30s`, `1h`, `45m` or `30s`, or null when it is not a positive
 * duration.
 */
function parseDuration(text) {
  const match = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?$/.exec(
    text.replace(/\s/g, ""),
  );
  if (match === null) {
    return null;
  }
  const [hours, minutes, seconds] = match
    .slice(1)
    .map((part) => Number(part ?? 0));
  const total = (hours * 60 + minutes) * 60 + seconds;
  return total > 0 ? total : null;
}

/** Formats `minutes` after midnight as `hh:mm`. */
function formatTime(minutes) {
  return `${pad(Math.floor(minutes / 60))}:${pad(minutes % 60)}`;
}

/** Returns the Unix seconds of `minutes` after the local midnight of `day`. */
function timestamp(day, minutes) {
  const date = new Date(day.getFullYear(), day.getMonth(), day.getDate());
  date.setMinutes(minutes);
  return date.getTime() / 1000;
}

/** Returns the day of the week of `date`, from 0 on Monday to 6 on Sunday. */
function weekday(date) {
  return (date.getDay() + 6) % 7;
}

/** Returns the Monday of the week of `date`. */
function mondayOf(date) {
  return new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate() - weekday(date),
  );
}

/** Returns the date `view` shows for `date`, the Monday of its week in the week view. */
function viewDate(view, date) {
  return view === "week" && date !== null ? mondayOf(date) : date;
}

/** Formats the local day of `date` as e.g. `Mon 30`. */
function shortDay(date) {
  return `${WEEKDAYS[weekday(date)]} ${date.getDate()}`;
}

/** Formats the local day of `date` as e.g. `30 Nov`. */
function dateMonth(date) {
  return `${date.getDate()} ${MONTHS[date.getMonth()].slice(0, 3)}`;
}

/** Formats the local day of `date` as e.g. `Mon 30 Nov`. */
function dayMonth(date) {
  return `${WEEKDAYS[weekday(date)]} ${dateMonth(date)}`;
}

/** Formats the days from `first` to `last` as e.g. `30 Nov – 6 Dec 2026` or `7 – 13 Dec 2026`. */
function rangeLabel(first, last) {
  const end = `${dateMonth(last)} ${last.getFullYear()}`;
  if (first.getFullYear() !== last.getFullYear()) {
    return `${dateMonth(first)} ${first.getFullYear()} – ${end}`;
  }
  if (first.getMonth() !== last.getMonth()) {
    return `${dateMonth(first)} – ${end}`;
  }
  return `${first.getDate()} – ${end}`;
}

/** Formats the local day of `date` as e.g. `Mon 30 Nov 2026`. */
function dayLabel(date) {
  return `${dayMonth(date)} ${date.getFullYear()}`;
}

/** The day of `date` with its key and whether its key is `todayKey`. */
function dayCell(date, todayKey) {
  const key = isoDate(date);
  return { date, key, today: key === todayKey };
}

/** Returns the local midnight of `date`. */
function midnight(date) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** Formats the local time of `seconds` (Unix) as `hh:mm`. */
function clockTime(seconds) {
  const date = new Date(seconds * 1000);
  return formatTime(date.getHours() * 60 + date.getMinutes());
}

function plural(count, noun) {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** Formats `seconds` as hours and minutes, e.g. `1h 5m` or `45m`. */
function duration(seconds) {
  const minutes = Math.floor(seconds / 60);
  if (minutes === 0) {
    return `${seconds}s`;
  }
  const hours = Math.floor(minutes / 60);
  return hours === 0 ? `${minutes}m` : `${hours}h ${minutes % 60}m`;
}

/** The local day `slot` started on as `YYYY-MM-DD`. */
function slotDay(slot) {
  return isoDate(new Date(slot.started_at * 1000));
}

/** The seconds `slot` ran until `now` (Unix seconds). */
function slotSeconds(slot, now) {
  return slot.stopped_at === null
    ? Math.max(0, now - slot.started_at)
    : slot.elapsed;
}

function slotKind(slot) {
  if (slot.stopped_at === null) {
    return "running";
  }
  return slot.publish_state === "published" ? "published" : "unpublished";
}

/** Sums `slots` by the local day they started on, with whether any of them is not published. */
function dayTotals(slots, now) {
  const totals = {};
  for (const slot of slots) {
    const key = slotDay(slot);
    totals[key] ??= { seconds: 0, unpublished: false };
    totals[key].seconds += slotSeconds(slot, now);
    totals[key].unpublished ||= slot.publish_state !== "published";
  }
  return totals;
}

/** The local clock minutes of `seconds` (Unix) on the day `key`, 24:00 when it is on a later day. */
function dayMinutes(seconds, key) {
  const date = new Date(seconds * 1000);
  if (isoDate(date) !== key) {
    return 24 * 60;
  }
  return date.getHours() * 60 + date.getMinutes() + date.getSeconds() / 60;
}

/**
 * Places `slots` started on the day `key` on the day timeline, in percent
 * of it, leaving out the parts outside of it.
 */
function place(slots, key, now) {
  const length = DAY_END - DAY_START;
  return slots.flatMap((slot) => {
    const from = Math.max(dayMinutes(slot.started_at, key), DAY_START);
    const to = Math.min(dayMinutes(slot.stopped_at ?? now, key), DAY_END);
    if (to <= from) {
      return [];
    }
    return [
      {
        slot,
        kind: slotKind(slot),
        minutes: to - from,
        offset: ((from - DAY_START) / length) * 100,
        size: ((to - from) / length) * 100,
      },
    ];
  });
}

document.addEventListener("alpine:init", () => {
  Alpine.data("timesheet", () => ({
    view: "day",
    date: null,
    profile: null,
    connections: [],
    unpublished: null,
    slots: [],
    clock: Date.now(),
    error: null,
    loaded: false,
    adding: false,
    editing: null,
    layout: LAYOUTS[0],
    duration,
    shortDay,

    async init() {
      const layout = localStorage.getItem(LAYOUT);
      if (LAYOUTS.includes(layout)) {
        this.layout = layout;
      }
      this.$watch("layout", (value) => localStorage.setItem(LAYOUT, value));
      this.read();
      history.replaceState(null, "", this.href(this.view, this.date));
      window.addEventListener("popstate", () => {
        this.read();
        this.loadSlots();
      });
      setInterval(() => {
        this.clock = Date.now();
      }, 60 * 1000);
      await this.load();
    },

    /** Reads the view and the date from the address, today without a date. */
    read() {
      const view = location.pathname.slice(PREFIX.length);
      this.view = VIEWS.includes(view) ? view : VIEWS[0];
      this.date = viewDate(
        this.view,
        parseDate(new URLSearchParams(location.search).get("date")),
      );
    },

    href(view, date) {
      return PREFIX + view + (date === null ? "" : `?date=${isoDate(date)}`);
    },

    /** The shown day. */
    get day() {
      return this.date ?? midnight(new Date(this.clock));
    },

    /** Now in Unix seconds. */
    get nowSeconds() {
      return Math.floor(this.clock / 1000);
    },

    get todayKey() {
      return isoDate(new Date(this.clock));
    },

    get label() {
      if (this.view === "month") {
        return `${this.monthName} ${this.day.getFullYear()}`;
      }
      if (this.view === "week") {
        const week = this.week;
        return rangeLabel(week[0].date, week.at(-1).date);
      }
      return dayLabel(this.day);
    },

    get pageTitle() {
      const today = this.view === "day" && isoDate(this.day) === this.todayKey;
      return `${today ? "Today" : this.label} · Nirvana`;
    },

    get monthName() {
      return MONTHS[this.day.getMonth()];
    },

    /** The days of the shown week from Monday to Sunday. */
    get week() {
      const day = this.day;
      const monday = day.getDate() - weekday(day);
      const todayKey = this.todayKey;
      const shownKey = isoDate(day);
      return WEEKDAYS.map((_, index) => {
        const date = new Date(
          day.getFullYear(),
          day.getMonth(),
          monday + index,
        );
        const cell = dayCell(date, todayKey);
        return { ...cell, shown: cell.key === shownKey };
      });
    },

    /** The weeks of the shown month from Monday to Sunday. */
    get weeks() {
      const day = this.day;
      const year = day.getFullYear();
      const month = day.getMonth();
      const days = new Date(year, month + 1, 0).getDate();
      const todayKey = this.todayKey;
      const weeks = [];
      for (
        let monday = 1 - weekday(new Date(year, month, 1));
        monday <= days;
        monday += 7
      ) {
        weeks.push(
          Array.from({ length: 7 }, (_, index) => {
            const date = new Date(year, month, monday + index);
            return {
              ...dayCell(date, todayKey),
              inMonth: date.getMonth() === month,
            };
          }),
        );
      }
      return weeks;
    },

    /** The address of the slots started on the shown days. */
    get slotsPath() {
      const days = this.view === "month" ? this.weeks.flat() : this.week;
      const first = days[0].date;
      const last = days.at(-1).date;
      const end = new Date(
        last.getFullYear(),
        last.getMonth(),
        last.getDate() + 1,
      );
      return `/slots?from=${first.getTime() / 1000}&to=${end.getTime() / 1000}`;
    },

    /** The totals of the loaded slots by day. */
    get totals() {
      return dayTotals(this.slots, this.nowSeconds);
    },

    /** The slots started on `key` (`YYYY-MM-DD`) from the first. */
    slotsOn(key) {
      return this.slots
        .filter((slot) => slotDay(slot) === key)
        .sort((a, b) => a.started_at - b.started_at);
    },

    /** The slots of the day of `cell` placed on the day timeline. */
    shape(cell) {
      return place(this.slotsOn(cell.key), cell.key, this.nowSeconds);
    },

    /** The slots of the shown day placed on the day timeline. */
    get blocks() {
      const key = isoDate(this.day);
      return place(this.slotsOn(key), key, this.nowSeconds);
    },

    /** The slots of the shown day from the newest, with the untracked gaps between them. */
    get rows() {
      const rows = [];
      let next = null;
      for (const slot of this.slotsOn(isoDate(this.day)).reverse()) {
        if (next !== null && next.started_at - slot.stopped_at >= GAP_SECONDS) {
          rows.push({
            key: `gap-${slot.id}`,
            gap: true,
            time: `${clockTime(slot.stopped_at)}–${clockTime(next.started_at)}`,
            untracked: `${duration(next.started_at - slot.stopped_at)} untracked · + add`,
          });
        }
        rows.push({ key: slot.id, slot, kind: slotKind(slot) });
        next = slot;
      }
      return rows;
    },

    /** The keys of the days on the timeline, the shown week or the shown day. */
    get timelineKeys() {
      return this.view === "week"
        ? this.week.map((cell) => cell.key)
        : [isoDate(this.day)];
    },

    /** The hour the timeline opens at, the opening hour or the hour of an earlier slot. */
    get openingHour() {
      const starts = this.timelineKeys.flatMap((key) =>
        this.slotsOn(key).map((slot) => dayMinutes(slot.started_at, key)),
      );
      return Math.floor(Math.min(OPENING_HOUR * 60, ...starts) / 60);
    },

    /** Changes when the timeline should scroll to its opening hour again. */
    get opening() {
      return `${this.loaded} ${this.timelineKeys[0]} ${this.openingHour}`;
    },

    /** Scrolls `timeline` to its opening hour. */
    openTimeline(timeline) {
      this.$nextTick(() => {
        timeline.scrollTop = this.openingHour * 60 - 10;
      });
    },

    seconds(slot) {
      return slotSeconds(slot, this.nowSeconds);
    },

    /** The start and the stop of `slot`, e.g. `09:00–10:30` or `09:00–now`. */
    timeRange(slot) {
      const stop =
        slot.stopped_at === null ? "now" : clockTime(slot.stopped_at);
      return `${clockTime(slot.started_at)}–${stop}`;
    },

    /** The total, the logs, the gaps and the tickets of the shown day. */
    get summary() {
      const now = this.nowSeconds;
      const slots = this.slotsOn(isoDate(this.day));
      const running = slots.some((slot) => slot.stopped_at === null);
      const logs = slots.length - (running ? 1 : 0);
      let total = 0;
      let unpublished = 0;
      let end = null;
      let gapSeconds = 0;
      let gaps = 0;
      const tickets = {};
      for (const slot of slots) {
        const seconds = slotSeconds(slot, now);
        const kind = slotKind(slot);
        total += seconds;
        if (kind === "unpublished") {
          unpublished += seconds;
        }
        if (end !== null && slot.started_at - end >= GAP_SECONDS) {
          gapSeconds += slot.started_at - end;
          gaps += 1;
        }
        end = Math.max(end ?? 0, slot.stopped_at ?? now);
        const { id, key, title } = slot.ticket;
        tickets[id] ??= {
          id,
          key,
          title,
          seconds: 0,
          unpublished: 0,
          logs: 0,
          running: false,
        };
        tickets[id].seconds += seconds;
        if (kind !== "published") {
          tickets[id].unpublished += seconds;
        }
        if (kind === "running") {
          tickets[id].running = true;
        } else {
          tickets[id].logs += 1;
        }
      }
      const sorted = Object.values(tickets).sort(
        (a, b) => b.seconds - a.seconds,
      );
      const most = sorted[0]?.seconds || 1;
      let facts = plural(logs, "log") + (running ? " + running" : "");
      if (slots.length > 0) {
        facts += ` · ${clockTime(slots[0].started_at)}–${running ? "now" : clockTime(end)}`;
      }
      return {
        total,
        facts,
        unpublished,
        allPublished: logs > 0 && unpublished === 0,
        gaps:
          gaps === 0
            ? ""
            : `${duration(gapSeconds)} untracked · ${plural(gaps, "gap")}`,
        tickets: sorted.map((ticket) => ({
          ...ticket,
          published: ((ticket.seconds - ticket.unpublished) / most) * 100,
          share: (ticket.unpublished / most) * 100,
          facts:
            plural(ticket.logs, "log") + (ticket.running ? " + running" : ""),
        })),
      };
    },

    /** The summed seconds of the shown month. */
    get monthSeconds() {
      return this.weeks
        .flat()
        .filter((cell) => cell.inMonth)
        .reduce((sum, cell) => sum + (this.totals[cell.key]?.seconds ?? 0), 0);
    },

    /** The summed time of `week`, empty when nothing is logged. */
    weekTotal(week) {
      const seconds = week.reduce(
        (sum, cell) => sum + (this.totals[cell.key]?.seconds ?? 0),
        0,
      );
      return seconds === 0 ? "" : duration(seconds);
    },

    /** The share of the expected work of a day in `seconds`, in percent. */
    barWidth(seconds) {
      return Math.min(100, (seconds / EXPECTED_SECONDS) * 100);
    },

    get weekend() {
      return weekday(this.day) >= 5;
    },

    /** The shown day, e.g. `Mon 30 Nov · today`. */
    get caption() {
      const caption = dayMonth(this.day);
      return isoDate(this.day) === this.todayKey
        ? `${caption} · today`
        : caption;
    },

    /** Where now is on the day timeline in percent, null when it is not on it. */
    get nowOffset() {
      const now = new Date(this.clock);
      const minutes = now.getHours() * 60 + now.getMinutes();
      if (minutes < DAY_START || minutes >= DAY_END) {
        return null;
      }
      return ((minutes - DAY_START) / (DAY_END - DAY_START)) * 100;
    },

    /** Where now is on the timeline of the shown day in percent, null when it is not on it. */
    get now() {
      return isoDate(this.day) === this.todayKey ? this.nowOffset : null;
    },

    get sub() {
      if (this.profile === null) {
        return "";
      }
      const publishing = this.connections
        .filter((connection) => connection.settings.publish)
        .map((connection) => connection.name);
      let target = "local only";
      if (publishing.length > 0) {
        target = `publishes to ${publishing.join(", ")}`;
      } else if (this.connections.length > 0) {
        target = "not publishing";
      }
      return `profile ${this.profile} · ${target}`;
    },

    /** Shows `view` of `date`, or of today when it is null. */
    go(view, date) {
      date = viewDate(view, date);
      const href = this.href(view, date);
      if (href === location.pathname + location.search) {
        return;
      }
      history.pushState(null, "", href);
      this.view = view;
      this.date = date;
      this.loadSlots();
    },

    /** Shows the next or the previous day, week or month. */
    step(delta) {
      const day = this.day;
      const days = this.view === "week" ? 7 * delta : delta;
      const date =
        this.view === "month"
          ? new Date(day.getFullYear(), day.getMonth() + delta, 1)
          : new Date(day.getFullYear(), day.getMonth(), day.getDate() + days);
      this.go(this.view, date);
    },

    /** Closes the log drawer and loads the slots again. */
    async changed() {
      this.adding = false;
      this.editing = null;
      this.error = null;
      try {
        const [unpublished] = await Promise.all([
          request("GET", "/slots/unpublished"),
          this.loadSlots(),
        ]);
        this.unpublished = unpublished;
      } catch (error) {
        this.error = error.message;
      }
    },

    /** Loads the slots of the shown days, unless other days are shown meanwhile. */
    async loadSlots() {
      const path = this.slotsPath;
      this.error = null;
      try {
        const slots = await request("GET", path);
        if (path === this.slotsPath) {
          this.slots = slots;
        }
      } catch (error) {
        this.error = error.message;
      }
    },

    async load() {
      this.error = null;
      const path = this.slotsPath;
      try {
        const [profiles, connections, unpublished, slots] = await Promise.all([
          request("GET", "/profiles"),
          request("GET", "/connections"),
          request("GET", "/slots/unpublished"),
          request("GET", path),
        ]);
        this.profile = profiles.find((profile) => profile.active)?.name ?? null;
        this.connections = connections;
        this.unpublished = unpublished;
        if (path === this.slotsPath) {
          this.slots = slots;
        }
      } catch (error) {
        this.error = error.message;
      } finally {
        this.loaded = true;
      }
    },
  }));

  /**
   * The form of `slot`, or of a new slot on `day` filled with the last full
   * hour, since a slot cannot end in the future. Typing a stop updates the
   * duration and typing a duration moves the stop. Changing the start keeps
   * the one typed last. An edited slot with an empty stop keeps running or is
   * reopened. An edit sends only the changed fields.
   */
  Alpine.data("slotForm", (day, slot) => {
    const hour = Math.max(new Date().getHours(), 1);
    return {
      slot,
      ticket: slot?.ticket.key ?? "",
      connection: "",
      day: isoDate(slot ? new Date(slot.started_at * 1000) : day),
      start: slot ? clockTime(slot.started_at) : formatTime((hour - 1) * 60),
      stop: slot
        ? slot.stopped_at === null
          ? ""
          : clockTime(slot.stopped_at)
        : formatTime(hour * 60),
      duration: duration(slot ? slot.elapsed : 60 * 60),
      /** The field typed last of `stop` and `duration`, null before either. */
      source: null,
      initial: null,
      publishedTo: [],
      error: null,
      busy: false,

      async init() {
        const connectionId = slot?.ticket.connection_id;
        this.connection =
          this.connections.find((connection) => connection.id === connectionId)
            ?.name ?? "";
        this.initial = {
          ticket: this.ticket,
          connection: this.connection,
          day: this.day,
          start: this.start,
          stop: this.stop,
          duration: this.duration,
        };
        if (this.readOnly) {
          try {
            const { targets } = await request("GET", `/slots/${slot.id}`);
            this.publishedTo = targets
              .filter((target) => target.state === "published")
              .map((target) => target.connection);
          } catch (error) {
            this.error = error.message;
          }
        }
      },

      get title() {
        return slot ? `slot #${slot.id}` : "add log";
      },

      /** Published slots cannot be changed. */
      get readOnly() {
        return slot?.publish_state === "published";
      },

      /** Whether the edited slot keeps running or is reopened. */
      get running() {
        return slot !== null && this.stop.trim() === "";
      },

      /** The ticket of a slot with publish entries cannot be changed. */
      get ticketLocked() {
        return slot !== null && slot.publish_state !== "unpublished";
      },

      get publishedText() {
        const to =
          this.publishedTo.length > 0
            ? ` to ${this.publishedTo.join(", ")}`
            : "";
        return `published${to}. published logs are read-only.`;
      },

      get dayLabel() {
        const day = parseDate(this.day);
        return day === null ? "" : dayLabel(day);
      },

      /** The seconds of the duration, the exact ones of the slot while it is not typed. */
      get durationSeconds() {
        if (slot && this.duration === this.initial?.duration) {
          return slot.elapsed;
        }
        return parseDuration(this.duration);
      },

      changed(field) {
        return this.initial !== null && this[field] !== this.initial[field];
      },

      get timesChanged() {
        return ["day", "start", "stop", "duration"].some((field) =>
          this.changed(field),
        );
      },

      startTyped() {
        if (this.source === "duration") {
          this.moveStop();
        } else {
          this.updateDuration();
        }
      },

      stopTyped() {
        this.source = "stop";
        this.updateDuration();
      },

      durationTyped() {
        this.source = "duration";
        this.moveStop();
      },

      updateDuration() {
        const start = parseTime(this.start);
        const stop = parseTime(this.stop);
        if (start !== null && stop !== null && stop > start) {
          this.duration = duration((stop - start) * 60);
        }
      },

      moveStop() {
        const start = parseTime(this.start);
        const seconds = parseDuration(this.duration);
        if (start !== null && seconds !== null) {
          this.stop = formatTime(Math.floor(start + seconds / 60) % (24 * 60));
        }
      },

      get timeError() {
        if (slot && !this.timesChanged) {
          return null;
        }
        if (parseTime(this.start) === null) {
          return "use hh:mm";
        }
        if (this.source === "duration") {
          return this.durationSeconds === null
            ? "use e.g. 1h 3m 30s, 45m or 30s"
            : null;
        }
        if (this.running) {
          return null;
        }
        const stop = parseTime(this.stop);
        if (stop === null) {
          return "use hh:mm";
        }
        return stop > parseTime(this.start) ? null : "stop must be after start";
      },

      get valid() {
        return (
          this.ticket.trim() !== "" &&
          parseDate(this.day) !== null &&
          this.timeError === null
        );
      },

      /** The fields to send, only the changed ones of an edit. */
      body() {
        const day = parseDate(this.day);
        const body = {};
        if (!slot || this.changed("ticket") || this.changed("connection")) {
          body.ticket = this.ticket.trim();
          body.connection = this.connection || undefined;
        }
        const moved = this.changed("day") || this.changed("start");
        if (!slot || moved) {
          body.started_at = timestamp(day, parseTime(this.start));
        }
        if (
          this.source === "duration" &&
          (!slot || moved || this.changed("duration"))
        ) {
          body.duration = this.durationSeconds;
        } else if (this.running) {
          if (this.changed("stop")) {
            body.stopped_at = null;
          }
        } else if (!slot || this.changed("day") || this.changed("stop")) {
          body.stopped_at = timestamp(day, parseTime(this.stop));
        }
        return body;
      },

      async submit() {
        this.busy = true;
        this.error = null;
        try {
          if (slot) {
            await request("PATCH", `/slots/${slot.id}`, this.body());
          } else {
            await request("POST", "/slots", this.body());
          }
          this.$dispatch("slot-changed");
        } catch (error) {
          this.error = error.message;
        } finally {
          this.busy = false;
        }
      },

      async remove() {
        this.busy = true;
        this.error = null;
        try {
          await request("DELETE", `/slots/${slot.id}`);
          this.$dispatch("slot-changed");
        } catch (error) {
          this.error = error.message;
        } finally {
          this.busy = false;
        }
      },
    };
  });
});
