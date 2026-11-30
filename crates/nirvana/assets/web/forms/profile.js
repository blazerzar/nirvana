import { request } from "/api.js";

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
        const profile = await request("POST", "/profiles", {
          name: this.name.trim(),
          switch: switchTo,
        });
        this.$dispatch("profile-created", profile);
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));
});
