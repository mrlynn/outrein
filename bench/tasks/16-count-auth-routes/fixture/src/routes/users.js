import { route, secure } from "../router.js";

secure("GET", "/users/me", () => {});
secure("PATCH", "/users/me", () => {});
route("POST", "/users", () => {}); // sign-up is open
route("GET", "/users/:id/avatar", () => {}, { auth: false });
