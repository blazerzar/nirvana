import { request } from "/api.js";
import "/forms/connection.js";
import "/forms/profile.js";

document.addEventListener("alpine:init", () => {
  Alpine.data("setup", () => ({
    step: null,
    profile: null,
    connections: [],
    error: null,

    async init() {
      if (Alpine.store("auth").missing) {
        return;
      }
      try {
        const profiles = await request("GET", "/profiles");
        this.profile = profiles.find((profile) => profile.active) ?? null;
        if (this.profile === null) {
          this.step = 0;
          return;
        }
        this.connections = await request("GET", "/connections");
        this.step = this.connections.length === 0 ? 1 : 2;
      } catch (error) {
        this.error = error.message;
      }
    },

    stepState(index) {
      if (index === this.step) {
        return "current";
      } else if (index < this.step) {
        return "done";
      }
      return "";
    },
  }));
});
