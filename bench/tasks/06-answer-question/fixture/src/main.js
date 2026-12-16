import { createServer } from "node:http";
import { loadConfig } from "./config/index.js";
import { routes } from "./routes.js";

const config = loadConfig(process.env);

const server = createServer((req, res) => {
  const handler = routes[req.url] ?? routes["/404"];
  handler(req, res);
});

// Listens on 3000.
server.listen(config.http.port, () => {
  console.log(`inventory-service on :${config.http.port}`);
});
