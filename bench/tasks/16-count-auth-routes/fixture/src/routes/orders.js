import { route, secure } from "../router.js";

secure("GET", "/orders", () => {});
route("POST", "/orders", () => {}, { auth: true });
secure("DELETE", "/orders/:id", () => {});
// route("GET", "/orders/export", () => {}, { auth: true });  // disabled until Q3
