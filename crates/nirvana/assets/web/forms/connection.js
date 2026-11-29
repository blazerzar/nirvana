import { api } from "/api.js";

const DEFAULT_SETTINGS = {
  jira: { publish: true, squash: false },
  linear: { publish: false, squash: false },
};

const TESTED_FIELDS = ["kind", "host", "identity", "token"];
const SAVED_FIELDS = ["name", "storage"];

document.addEventListener("alpine:init", () => {
  Alpine.data("connectionForm", ({ requireTest, storage }) => ({
    kind: "jira-cloud",
    name: "",
    host: "",
    identity: "",
    token: "",
    storage,
    ...DEFAULT_SETTINGS.jira,
    test: null,
    runs: 0,
    ms: null,
    error: null,
    busy: false,

    init() {
      for (const field of [...TESTED_FIELDS, ...SAVED_FIELDS]) {
        this.$watch(field, () => {
          this.error = null;
        });
      }
      for (const field of TESTED_FIELDS) {
        this.$watch(field, () => {
          this.test = null;
          this.runs++;
        });
      }
      this.$watch("jira", (jira) => {
        Object.assign(this, DEFAULT_SETTINGS[jira ? "jira" : "linear"], {
          host: "",
          identity: "",
          token: "",
        });
      });
      this.$watch("publish", (publish) => {
        if (!publish) {
          this.squash = false;
        }
      });
    },

    get jira() {
      return this.kind !== "linear";
    },

    get filled() {
      return (
        this.name.trim() !== "" &&
        this.host.trim() !== "" &&
        this.token.trim() !== "" &&
        (this.kind !== "jira-cloud" || this.identity.trim() !== "")
      );
    },

    get canSave() {
      return this.filled && !this.busy && (!requireTest || this.test === "ok");
    },

    connection() {
      return {
        kind: this.kind,
        host: this.host,
        identity: this.kind === "jira-cloud" ? this.identity : null,
        token: this.token,
      };
    },

    async runTest() {
      const run = ++this.runs;
      this.test = "testing";
      this.error = null;
      const started = performance.now();
      let error = null;
      try {
        const response = await api(
          "POST",
          "/connection-tests",
          this.connection(),
        );
        if (!response.ok) {
          error = (await response.json()).error;
        }
      } catch (failure) {
        error = failure.message;
      }
      if (run !== this.runs) {
        return;
      }
      this.ms = Math.round(performance.now() - started);
      this.test = error === null ? "ok" : "fail";
      this.error = error;
    },

    async save() {
      this.busy = true;
      this.error = null;
      try {
        const response = await api("POST", "/connections", {
          ...this.connection(),
          name: this.name.trim(),
          storage: this.storage,
          publish: this.publish,
          squash: this.squash,
        });
        const body = await response.json();
        if (!response.ok) {
          this.error = body.error;
          return;
        }
        this.$dispatch("connection-added", { ...body, ms: this.ms });
      } catch (error) {
        this.error = error.message;
      } finally {
        this.busy = false;
      }
    },
  }));
});
