import { api } from "/api.js";
import "/forms/profile.js";

const PREFIX = "/profiles/";

const PROVIDERS = {
  "jira-cloud": "Jira Cloud",
  "jira-dc": "Jira Data Center",
  linear: "Linear",
};

/** Returns the name of the profile in the address, or null without one. */
function nameInPath() {
  if (!location.pathname.startsWith(PREFIX)) {
    return null;
  }
  try {
    return decodeURIComponent(location.pathname.slice(PREFIX.length)) || null;
  } catch {
    return null;
  }
}

document.addEventListener("alpine:init", () => {
  Alpine.data("profiles", () => ({
    profiles: [],
    viewing: null,
    selected: null,
    error: null,
    busy: false,
    loading: false,
    connections: null,
    views: 0,
    creating: false,
    deleting: false,
    removing: null,

    async init() {
      const title = document.title;
      this.$watch("viewing", (name) => {
        document.title = name === null ? title : `${title} | ${name}`;
      });
      window.addEventListener("popstate", () => this.select(nameInPath()));
      await this.load();
    },

    get viewed() {
      return this.profiles.find((profile) => profile.name === this.viewing);
    },

    /** Loads the profiles and views the one named `name`. */
    async load(name = this.viewing ?? nameInPath()) {
      this.loading = true;
      try {
        const response = await api("GET", "/profiles");
        const body = await response.json();
        if (!response.ok) {
          this.error = body.error;
          return;
        }
        await this.select(name, body);
      } catch (error) {
        this.error = error.message;
      } finally {
        this.loading = false;
      }
    },

    /**
     * Views the profile named `name` of `profiles` once its connections are
     * loaded, unless another profile is viewed in the meantime.
     */
    async view(name, profiles = this.profiles) {
      const run = ++this.views;
      this.loading = true;
      this.selected = name;
      let connections = [];
      let error = null;
      if (name !== null) {
        try {
          const response = await api(
            "GET",
            `/connections?profile=${encodeURIComponent(name)}`,
          );
          const body = await response.json();
          if (response.ok) {
            connections = body;
          } else {
            connections = null;
            error = body.error;
          }
        } catch (failure) {
          connections = null;
          error = failure.message;
        }
      }
      if (run !== this.views) {
        return;
      }
      this.profiles = profiles;
      this.connections = connections;
      this.viewing = name;
      this.error = error;
      this.loading = false;
    },

    provider(connection) {
      return PROVIDERS[connection.kind];
    },

    signIn(connection) {
      switch (connection.kind) {
        case "jira-cloud":
          return [connection.host, connection.identity, "API token"]
            .filter((part) => part !== null)
            .join(" · ");
        case "jira-dc":
          return `${connection.host} · personal access token`;
        default:
          return `${connection.host} · API key`;
      }
    },

    secret(connection) {
      return connection.kind === "linear" ? "API key" : "token";
    },

    mode(connection) {
      const { publish, squash } = connection.settings;
      if (!publish) {
        return "ticket names only · not publishing";
      }
      return `publishing · ${squash ? "squashed per day" : "one per slot"}`;
    },

    href(name) {
      return PREFIX + encodeURIComponent(name);
    },

    /**
     * Views the profile named `name` of `profiles`, or the active one when
     * there is none, and puts it in the address.
     */
    async select(name, profiles = this.profiles) {
      const profile =
        profiles.find((profile) => profile.name === name) ??
        profiles.find((profile) => profile.active) ??
        profiles[0];
      const selected = profile?.name ?? null;
      if (selected !== nameInPath()) {
        const path = selected === null ? "/profiles" : this.href(selected);
        history.replaceState(null, "", path);
      }
      await this.view(selected, profiles);
    },

    /** Views the clicked profile, unless the click opens a new tab. */
    open(event, name) {
      if (event.metaKey || event.ctrlKey || event.shiftKey) {
        return;
      }
      event.preventDefault();
      if (this.busy || this.loading || name === this.selected) {
        return;
      }
      history.pushState(null, "", this.href(name));
      this.view(name);
    },

    /** Closes the new profile modal and views the profile named `name`. */
    async created(name) {
      this.creating = false;
      history.pushState(null, "", this.href(name));
      await this.load(name);
    },

    /** Closes the delete modal and views the active profile. */
    async deleted() {
      this.deleting = false;
      await this.load(null);
    },

    /** Closes the remove modal and loads the connections again. */
    async removed() {
      this.removing = null;
      await this.view(this.viewing);
    },

    async switchTo(name) {
      this.busy = true;
      this.error = null;
      try {
        const response = await api(
          "POST",
          `/profiles/${encodeURIComponent(name)}/switch`,
        );
        if (!response.ok) {
          this.error = (await response.json()).error;
          return;
        }
        await this.load();
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));

  Alpine.data("deleteProfile", (name) => ({
    name,
    typed: "",
    error: null,
    busy: false,

    get confirmed() {
      return this.typed === this.name;
    },

    async submit() {
      this.busy = true;
      this.error = null;
      try {
        const response = await api(
          "DELETE",
          `/profiles/${encodeURIComponent(this.name)}`,
        );
        if (!response.ok) {
          this.error = (await response.json()).error;
          return;
        }
        this.$dispatch("profile-deleted");
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));

  Alpine.data("connectionCard", (connection) => ({
    open: false,
    test: null,
    ms: null,
    testError: null,
    saveError: null,
    busy: false,
    publish: connection.settings.publish,
    squash: connection.settings.squash,
    host: connection.host,
    identity: connection.identity ?? "",
    token: "",
    storage: connection.storage,

    init() {
      this.$watch("settings", (settings) => this.save(settings));
      this.$watch("storage", (storage) => this.moveToken(storage));
    },

    get kind() {
      return this.connection.kind;
    },

    get jira() {
      return this.kind !== "linear";
    },

    get signInChanged() {
      return (
        this.host.trim() !== this.connection.host ||
        (this.kind === "jira-cloud" &&
          this.identity.trim() !== (this.connection.identity ?? ""))
      );
    },

    /**
     * Sends a request for this connection while the card is busy and
     * returns its error, or null when it succeeded.
     */
    async request(method, path, body) {
      this.busy = true;
      this.saveError = null;
      try {
        const response = await api(method, path, body);
        if (!response.ok) {
          this.saveError = (await response.json()).error;
        }
      } catch (failure) {
        this.saveError = failure.message;
      } finally {
        this.busy = false;
      }
      return this.saveError;
    },

    /** Loads the connections again and shows the saved sign-in. */
    async reload() {
      await this.view(this.viewing);
      this.host = this.connection.host;
      this.identity = this.connection.identity ?? "";
      this.storage = this.connection.storage;
    },

    async saveSignIn() {
      const edit = { host: this.host.trim() };
      if (this.kind === "jira-cloud") {
        edit.identity = this.identity.trim();
      }
      if ((await this.request("PATCH", this.path(), edit)) === null) {
        await this.reload();
      }
    },

    /** Replaces the stored token and tests the connection with it. */
    async saveToken() {
      const path = `/credentials/${encodeURIComponent(this.connection.name)}`;
      if ((await this.request("PUT", path, { token: this.token })) === null) {
        this.token = "";
        await this.runTest();
      }
    },

    /** Moves the token to `storage`, or shows where it is when it fails. */
    async moveToken(storage) {
      if (storage === this.connection.storage) {
        return;
      }
      const path = `/credentials/${encodeURIComponent(this.connection.name)}/move`;
      if ((await this.request("POST", path, { to: storage })) === null) {
        await this.reload();
      } else {
        this.storage = this.connection.storage;
      }
    },

    get settings() {
      return { publish: this.publish, squash: this.publish && this.squash };
    },

    path(suffix = "") {
      return `/connections/${encodeURIComponent(this.connection.name)}${suffix}`;
    },

    async runTest() {
      this.test = "testing";
      this.testError = null;
      const started = performance.now();
      let error = null;
      try {
        const response = await api("POST", this.path("/test"));
        if (!response.ok) {
          error = (await response.json()).error;
        }
      } catch (failure) {
        error = failure.message;
      }
      this.ms = Math.round(performance.now() - started);
      this.test = error === null ? "ok" : "fail";
      this.testError = error;
    },

    /**
     * Saves `settings`, or shows the saved ones again when it fails. The
     * toggles ignore clicks while it saves.
     */
    async save(settings) {
      const saved = this.connection.settings;
      if (
        settings.publish === saved.publish &&
        settings.squash === saved.squash
      ) {
        return;
      }
      this.busy = true;
      this.saveError = null;
      let error = null;
      try {
        const response = await api("PATCH", this.path("/settings"), settings);
        if (!response.ok) {
          error = (await response.json()).error;
        }
      } catch (failure) {
        error = failure.message;
      }
      this.busy = false;
      if (error === null) {
        this.connection.settings = settings;
        this.squash = settings.squash;
        return;
      }
      this.saveError = error;
      this.publish = saved.publish;
      this.squash = saved.squash;
    },
  }));

  Alpine.data("removeConnection", (name) => ({
    name,
    withTickets: false,
    error: null,
    busy: false,

    async submit() {
      this.busy = true;
      this.error = null;
      try {
        const response = await api(
          "DELETE",
          `/connections/${encodeURIComponent(this.name)}?with_tickets=${this.withTickets}`,
        );
        if (!response.ok) {
          this.error = (await response.json()).error;
          return;
        }
        this.$dispatch("connection-removed");
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));
});
