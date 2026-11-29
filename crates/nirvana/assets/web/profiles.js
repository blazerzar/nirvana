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
});
