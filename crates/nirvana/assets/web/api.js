export const KEY = "nirvana.key";

/**
 * Calls the API with the web key. A rejected key is forgotten. Throws when
 * the server cannot be reached.
 */
export async function api(method, path, body) {
  const headers = { Authorization: `Bearer ${localStorage.getItem(KEY)}` };
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  const payload = body === undefined ? undefined : JSON.stringify(body);
  let response;
  try {
    response = await fetch(`/api${path}`, { method, headers, body: payload });
  } catch (error) {
    throw new Error(`couldn't reach nirvana: ${error.message}`);
  }
  if (response.status === 401) {
    localStorage.removeItem(KEY);
    Alpine.store("auth").missing = true;
  }
  return response;
}

/**
 * Calls the API and returns the response body, or null without one. Throws
 * the error of a failed call.
 */
export async function request(method, path, body) {
  const response = await api(method, path, body);
  if (!response.ok) {
    throw new Error((await response.json()).error);
  }
  return response.status === 204 ? null : response.json();
}
