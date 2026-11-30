import { api } from "/api.js";
import "/forms/connection.js";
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
    adding: false,
    renaming: null,
    renameError: null,

    async init() {
      const title = document.title;
      this.$watch("viewing", (name) => {
        this.renaming = null;
        this.renameError = null;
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

    /** Closes the add connection modal and loads the connections again. */
    async added() {
      this.adding = false;
      await this.view(this.viewing);
    },

    /** Closes the remove modal and loads the connections again. */
    async removed() {
      this.removing = null;
      await this.view(this.viewing);
    },

    /** Renames the viewed profile to the typed name. */
    async renameProfile() {
      const name = this.renaming.trim();
      if (name === "") {
        return;
      }
      if (name === this.viewing) {
        this.renaming = null;
        return;
      }
      this.busy = true;
      this.renameError = null;
      try {
        const response = await api(
          "PATCH",
          `/profiles/${encodeURIComponent(this.viewing)}`,
          { name },
        );
        if (!response.ok) {
          this.renameError = (await response.json()).error;
          return;
        }
        this.renaming = null;
        history.replaceState(null, "", this.href(name));
        await this.load(name);
      } catch (error) {
        this.renameError = error.message;
      } finally {
        this.busy = false;
      }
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

  Alpine.data("connectionCard", () => ({
    open: false,
    test: null,
    ms: null,
    testError: null,
    saveError: null,
    saved: null,
    busy: false,
    name: "",
    host: "",
    identity: "",
    token: "",
    storage: null,
    publish: false,
    squash: false,

    init() {
      this.reset();
    },

    get kind() {
      return this.connection.kind;
    },

    get jira() {
      return this.kind !== "linear";
    },

    /** Shows the saved connection in the form. */
    reset() {
      const connection = this.connection;
      this.name = connection.name;
      this.host = connection.host;
      this.identity = connection.identity ?? "";
      this.token = "";
      this.storage = connection.storage;
      this.publish = connection.settings.publish;
      this.squash = connection.settings.squash;
    },

    /** The changed name, host and email. */
    get edit() {
      const edit = {};
      if (this.name.trim() !== this.connection.name) {
        edit.name = this.name.trim();
      }
      if (this.host.trim() !== this.connection.host) {
        edit.host = this.host.trim();
      }
      if (
        this.kind === "jira-cloud" &&
        this.identity.trim() !== (this.connection.identity ?? "")
      ) {
        edit.identity = this.identity.trim();
      }
      return edit;
    },

    get settings() {
      return { publish: this.publish, squash: this.publish && this.squash };
    },

    /** The saved settings, with squash off while publish is off. */
    get savedSettings() {
      const { publish, squash } = this.connection.settings;
      return { publish, squash: publish && squash };
    },

    get settingsChanged() {
      const saved = this.savedSettings;
      return (
        this.settings.publish !== saved.publish ||
        this.settings.squash !== saved.squash
      );
    },

    get tokenChanged() {
      return this.token.trim() !== "";
    },

    get dirty() {
      const saved = this.savedSettings;
      return [
        ...Object.keys(this.edit).map(() => true),
        this.tokenChanged,
        this.storage !== this.connection.storage,
        this.settings.publish !== saved.publish,
        this.settings.squash !== saved.squash,
      ].filter(Boolean).length;
    },

    get signInChanged() {
      return (
        "host" in this.edit || "identity" in this.edit || this.tokenChanged
      );
    },

    get nameError() {
      const name = this.name.trim();
      if (name === "") {
        return "a name is required";
      }
      const taken = this.connections.some(
        (other) => other.id !== this.connection.id && other.name === name,
      );
      return taken ? "another connection in this profile has this name" : null;
    },

    get hostError() {
      return this.host.trim() === "" ? "a url is required" : null;
    },

    get identityError() {
      return this.kind === "jira-cloud" && this.identity.trim() === ""
        ? "an email is required"
        : null;
    },

    get invalid() {
      return (
        this.nameError !== null ||
        this.hostError !== null ||
        this.identityError !== null
      );
    },

    get status() {
      if (this.dirty > 0) {
        const changes = `${this.dirty} unsaved change${this.dirty === 1 ? "" : "s"}`;
        return this.signInChanged
          ? `${changes} · saving tests the sign-in`
          : changes;
      }
      if (this.saved === "tested") {
        return "✓ saved · testing the sign-in";
      }
      return this.saved === "saved" ? "✓ saved" : "no changes";
    },

    path(name = this.connection.name, suffix = "") {
      return `/connections/${encodeURIComponent(name)}${suffix}`;
    },

    credential(name, suffix = "") {
      return `/credentials/${encodeURIComponent(name)}${suffix}`;
    },

    discard() {
      this.reset();
      this.saved = null;
      this.saveError = null;
    },

    /**
     * Saves the changes in order and stops at the first that fails. The
     * connections are loaded again either way, so the form shows what is
     * left unsaved. A changed sign-in is tested after it is saved.
     */
    async save() {
      this.busy = true;
      this.loading = true;
      this.saveError = null;
      this.saved = null;
      const signIn = this.signInChanged;
      const edit = this.edit;
      let name = this.connection.name;
      const steps = [];
      if (Object.keys(edit).length > 0) {
        steps.push(async () => {
          await this.send("PATCH", this.path(name), edit);
          name = edit.name ?? name;
        });
      }
      if (this.tokenChanged) {
        const token = this.token.trim();
        steps.push(async () => {
          await this.send("PUT", this.credential(name), { token });
          this.token = "";
        });
      }
      if (this.storage !== this.connection.storage) {
        const to = this.storage;
        steps.push(() =>
          this.send("POST", this.credential(name, "/move"), { to }),
        );
      }
      if (this.settingsChanged) {
        const settings = this.settings;
        steps.push(() =>
          this.send("PATCH", this.path(name, "/settings"), settings),
        );
      }
      try {
        for (const step of steps) {
          await step();
        }
      } catch (error) {
        this.saveError = error.message;
      }
      await this.view(this.viewing);
      this.busy = false;
      if (this.saveError !== null) {
        return;
      }
      this.reset();
      this.saved = signIn ? "tested" : "saved";
      if (signIn) {
        await this.runTest();
        this.saved = "saved";
      }
    },

    /** Sends a request and throws its error when it fails. */
    async send(method, path, body) {
      const response = await api(method, path, body);
      if (!response.ok) {
        throw new Error((await response.json()).error);
      }
    },

    async runTest() {
      this.test = "testing";
      this.testError = null;
      const started = performance.now();
      let error = null;
      try {
        await this.send("POST", this.path(this.connection.name, "/test"));
      } catch (failure) {
        error = failure.message;
      }
      this.ms = Math.round(performance.now() - started);
      this.test = error === null ? "ok" : "fail";
      this.testError = error;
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
