const KEY = "nirvana.key";

const linkedKey = new URLSearchParams(location.hash.slice(1)).get("key");
if (linkedKey) {
  localStorage.setItem(KEY, linkedKey);
  history.replaceState(null, "", location.pathname + location.search);
}

/** Calls the API with the web key. A rejected key is forgotten. */
async function api(method, path, body) {
  const headers = { Authorization: `Bearer ${localStorage.getItem(KEY)}` };
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  const response = await fetch(`/api${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (response.status === 401) {
    localStorage.removeItem(KEY);
    Alpine.store("auth").missing = true;
  }
  return response;
}

document.addEventListener("alpine:init", () => {
  Alpine.store("auth", { missing: localStorage.getItem(KEY) === null });
});

document.addEventListener("alpine:initialized", () => {
  if (!Alpine.store("auth").missing) {
    api("GET", "/info");
  }
});
