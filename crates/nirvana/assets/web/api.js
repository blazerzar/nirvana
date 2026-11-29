export const KEY = "nirvana.key";

/** Calls the API with the web key. A rejected key is forgotten. */
export async function api(method, path, body) {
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
