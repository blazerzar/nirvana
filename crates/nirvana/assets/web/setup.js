import "/forms/connection.js";
import "/forms/profile.js";

document.addEventListener("alpine:init", () => {
  Alpine.data("setup", () => ({
    step: 0,
    profile: null,
    connections: [],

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
