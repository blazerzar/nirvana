import { api } from "/api.js";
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
        const profiles = await this.load("/profiles");
        this.profile = profiles.find((profile) => profile.active) ?? null;
        if (this.profile === null) {
          this.step = 0;
          return;
        }
        this.connections = await this.load("/connections");
        this.step = this.connections.length === 0 ? 1 : 2;
      } catch (error) {
        this.error = error.message;
      }
    },

    async load(path) {
      const response = await api("GET", path);
      const body = await response.json();
      if (!response.ok) {
        throw new Error(body.error);
      }
      return body;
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
