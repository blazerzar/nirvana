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

const currentNavItem = document.querySelector(".nav-item.active");

function markNavItem(item) {
  for (const navItem of document.querySelectorAll(".nav-item")) {
    navItem.classList.toggle("active", navItem === item);
  }
}

/** Keeps a clicked nav item marked while its page loads. */
document.querySelector(".nav")?.addEventListener("click", (event) => {
  const item = event.target.closest(".nav-item");
  const newTab =
    event.metaKey || event.ctrlKey || event.shiftKey || event.altKey;
  if (item !== null && event.button === 0 && !newTab) {
    markNavItem(item);
  }
});

/** Marks the current page again when the browser restores it from history. */
window.addEventListener("pageshow", (event) => {
  if (event.persisted) {
    markNavItem(currentNavItem);
  }
});
