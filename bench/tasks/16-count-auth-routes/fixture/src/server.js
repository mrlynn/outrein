import { router } from "./router.js";
import "./routes/users.js";
import "./routes/orders.js";
import "./routes/public.js";

export function start() {
  return router;
}
