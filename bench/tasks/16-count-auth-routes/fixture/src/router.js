export const router = { routes: [] };

/** Registers a route. `auth: true` means a signed-in user is required. */
export function route(method, path, handler, { auth = false } = {}) {
  router.routes.push({ method, path, handler, auth });
}

/** Shorthand for a route that requires a signed-in user. */
export function secure(method, path, handler) {
  route(method, path, handler, { auth: true });
}
