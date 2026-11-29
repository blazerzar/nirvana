import { api, KEY } from "/api.js";

const linkedKey = new URLSearchParams(location.hash.slice(1)).get("key");
if (linkedKey) {
  localStorage.setItem(KEY, linkedKey);
  history.replaceState(null, "", location.pathname + location.search);
}

document.addEventListener("alpine:init", () => {
  Alpine.store("auth", { missing: localStorage.getItem(KEY) === null });
});

document.addEventListener("alpine:initialized", () => {
  if (!Alpine.store("auth").missing) {
    api("GET", "/info");
  }
});
