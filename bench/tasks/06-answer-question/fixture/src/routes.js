export const routes = {
  "/health": (req, res) => res.end("ok"),
  "/stock": (req, res) => res.end(JSON.stringify({ widgets: 12, gadgets: 0 })),
  "/404": (req, res) => {
    res.statusCode = 404;
    res.end("not found");
  },
};
