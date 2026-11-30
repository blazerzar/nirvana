import { request } from "/api.js";

const PREFIX = "/timesheet/";
const VIEWS = ["day", "month"];

/** The first and the last minute of the day timeline. */
const DAY_START = 8 * 60;
const DAY_END = 20 * 60;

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

/** Formats the local day of `date` as e.g. `Mon 30`. */
function shortDay(date) {
  return `${WEEKDAYS[weekday(date)]} ${date.getDate()}`;
}

/** Formats the local day of `date` as e.g. `Mon 30 Nov`. */
function dayMonth(date) {
  return `${shortDay(date)} ${MONTHS[date.getMonth()].slice(0, 3)}`;
}

/** Formats the local day of `date` as e.g. `Mon 30 Nov 2026`. */
function dayLabel(date) {
  return `${dayMonth(date)} ${date.getFullYear()}`;
}

function isToday(date) {
  return isoDate(date) === isoDate(today());
}

/** The day of `date` with its key and whether its key is `todayKey`. */
function dayCell(date, todayKey) {
  const key = isoDate(date);
  return { date, key, today: key === todayKey };
}

function today() {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate());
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

document.addEventListener("alpine:init", () => {
  Alpine.data("timesheet", () => ({
    view: "day",
    date: null,
    profile: null,
    connections: [],
    unpublished: null,
    error: null,
    loaded: false,
    adding: false,
    duration,
    shortDay,

    async init() {
      this.read();
      history.replaceState(null, "", this.href(this.view, this.date));
      window.addEventListener("popstate", () => this.read());
      await this.load();
    },

    /** Reads the view and the date from the address, today without a date. */
    read() {
      const view = location.pathname.slice(PREFIX.length);
      this.view = VIEWS.includes(view) ? view : VIEWS[0];
      this.date = parseDate(new URLSearchParams(location.search).get("date"));
    },

    href(view, date) {
      return PREFIX + view + (date === null ? "" : `?date=${isoDate(date)}`);
    },

    /** The shown day. */
    get day() {
      return this.date ?? today();
    },

    get label() {
      const day = this.day;
      if (this.view === "month") {
        return `${MONTHS[day.getMonth()]} ${day.getFullYear()}`;
      }
      return dayLabel(day);
    },

    /** The days of the shown week from Monday to Sunday. */
    get week() {
      const day = this.day;
      const monday = day.getDate() - weekday(day);
      const todayKey = isoDate(today());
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
      const todayKey = isoDate(today());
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

    get weekend() {
      return weekday(this.day) >= 5;
    },

    /** The shown day, e.g. `Mon 30 Nov · today`. */
    get caption() {
      const caption = dayMonth(this.day);
      return isToday(this.day) ? `${caption} · today` : caption;
    },

    /** Where now is on the timeline of the shown day in percent, null when it is not on it. */
    get now() {
      const now = new Date();
      const minutes = now.getHours() * 60 + now.getMinutes();
      if (!isToday(this.day) || minutes < DAY_START || minutes >= DAY_END) {
        return null;
      }
      return ((minutes - DAY_START) / (DAY_END - DAY_START)) * 100;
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
      const href = this.href(view, date);
      if (href === location.pathname + location.search) {
        return;
      }
      history.pushState(null, "", href);
      this.view = view;
      this.date = date;
    },

    /** Shows the next or the previous day or month. */
    step(delta) {
      const day = this.day;
      const date =
        this.view === "month"
          ? new Date(day.getFullYear(), day.getMonth() + delta, 1)
          : new Date(day.getFullYear(), day.getMonth(), day.getDate() + delta);
      this.go(this.view, date);
    },

    /** Closes the add log drawer and loads the unpublished total again. */
    async added() {
      this.adding = false;
      this.error = null;
      try {
        this.unpublished = await request("GET", "/slots/unpublished");
      } catch (error) {
        this.error = error.message;
      }
    },

    async load() {
      this.error = null;
      try {
        const [profiles, connections, unpublished] = await Promise.all([
          request("GET", "/profiles"),
          request("GET", "/connections"),
          request("GET", "/slots/unpublished"),
        ]);
        this.profile = profiles.find((profile) => profile.active)?.name ?? null;
        this.connections = connections;
        this.unpublished = unpublished;
      } catch (error) {
        this.error = error.message;
      } finally {
        this.loaded = true;
      }
    },
  }));

  /**
   * The form of a new slot on `day`, filled with the last full hour, since
   * a slot cannot end in the future.
   */
  Alpine.data("slotForm", (day) => {
    const hour = Math.max(new Date().getHours(), 1);
    return {
      ticket: "",
      connection: "",
      day: isoDate(day),
      start: formatTime((hour - 1) * 60),
      stop: formatTime(hour * 60),
      error: null,
      busy: false,

      get dayLabel() {
        const day = parseDate(this.day);
        return day === null ? "" : dayLabel(day);
      },

      get timeError() {
        const start = parseTime(this.start);
        const stop = parseTime(this.stop);
        if (start === null || stop === null) {
          return "use hh:mm";
        }
        return stop > start ? null : "stop must be after start";
      },

      get durationText() {
        if (this.timeError !== null) {
          return "";
        }
        return duration((parseTime(this.stop) - parseTime(this.start)) * 60);
      },

      get valid() {
        return (
          this.ticket.trim() !== "" &&
          parseDate(this.day) !== null &&
          this.timeError === null
        );
      },

      async submit() {
        this.busy = true;
        this.error = null;
        const day = parseDate(this.day);
        try {
          const slot = await request("POST", "/slots", {
            ticket: this.ticket.trim(),
            connection: this.connection || undefined,
            started_at: timestamp(day, parseTime(this.start)),
            stopped_at: timestamp(day, parseTime(this.stop)),
          });
          this.$dispatch("slot-added", slot);
        } catch (error) {
          this.error = error.message;
        } finally {
          this.busy = false;
        }
      },
    };
  });
});
