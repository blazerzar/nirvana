import { api } from "/api.js";

document.addEventListener("alpine:init", () => {
  Alpine.data("profileForm", ({ switch: switchTo }) => ({
    name: "",
    error: null,
    busy: false,

    get valid() {
      return this.name.trim() !== "";
    },

    async submit() {
      this.busy = true;
      this.error = null;
      try {
        const response = await api("POST", "/profiles", {
          name: this.name.trim(),
          switch: switchTo,
        });
        const body = await response.json();
        if (response.ok) {
          this.$dispatch("profile-created", body);
        } else {
          this.error = body.error;
        }
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));
});
