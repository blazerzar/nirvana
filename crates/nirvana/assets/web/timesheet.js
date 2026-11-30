import { request } from "/api.js";

const PREFIX = "/timesheet/";
const VIEWS = ["day", "month"];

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

/** Formats the local day of `date` as `YYYY-MM-DD`. */
function isoDate(date) {
  const pad = (number) => String(number).padStart(2, "0");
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
    duration,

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
      const month = MONTHS[day.getMonth()];
      if (this.view === "month") {
        return `${month} ${day.getFullYear()}`;
      }
      return `${WEEKDAYS[day.getDay()]} ${day.getDate()} ${month.slice(0, 3)} ${day.getFullYear()}`;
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

    async load() {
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
});
