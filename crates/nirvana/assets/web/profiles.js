import { api } from "/api.js";
import "/forms/profile.js";

const PREFIX = "/profiles/";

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
    error: null,
    busy: false,
    creating: false,
    deleting: false,

    async init() {
      const title = document.title;
      this.$watch("viewing", (name) => {
        this.error = null;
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
      try {
        const response = await api("GET", "/profiles");
        const body = await response.json();
        if (!response.ok) {
          this.error = body.error;
          return;
        }
        this.profiles = body;
        this.select(name);
      } catch (error) {
        this.error = error.message;
      }
    },

    href(name) {
      return PREFIX + encodeURIComponent(name);
    },

    /**
     * Views the profile named `name`, or the active one when there is none,
     * and puts it in the address.
     */
    select(name) {
      const profile =
        this.profiles.find((profile) => profile.name === name) ??
        this.profiles.find((profile) => profile.active) ??
        this.profiles[0];
      this.viewing = profile?.name ?? null;
      if (this.viewing !== nameInPath()) {
        const path =
          this.viewing === null ? "/profiles" : this.href(this.viewing);
        history.replaceState(null, "", path);
      }
    },

    /** Views the clicked profile, unless the click opens a new tab. */
    open(event, name) {
      if (event.metaKey || event.ctrlKey || event.shiftKey) {
        return;
      }
      event.preventDefault();
      if (this.busy || name === this.viewing) {
        return;
      }
      history.pushState(null, "", this.href(name));
      this.viewing = name;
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
