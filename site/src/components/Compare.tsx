import { Box, Typography } from "@mui/material";

const ROWS: { label: string; outrein: string; cloud: string }[] = [
  { label: "Privacy", outrein: "Models and chats stay on your Mac. Nothing from those tools is uploaded.", cloud: "Cloud services. Chats go to their servers." },
  { label: "Cost", outrein: "Free and MIT licensed. No account and no subscription.", cloud: "Free tiers and paid plans." },
  { label: "Offline", outrein: "Works once a model is on this Mac.", cloud: "Needs a network." },
  { label: "Open source", outrein: "Yes. The source is on GitHub.", cloud: "The products themselves are not open source." },
  { label: "Data ownership", outrein: "Your Mac, your files, your export if you want one.", cloud: "Held by the service, under its terms." },
];

export function CompareTable() {
  return (
    <Box sx={{ overflowX: "auto", borderRadius: "16px", boxShadow: "var(--oh-shadow-card)", bgcolor: "var(--oh-elevated)" }}>
      <Box component="table" sx={{ width: "100%", borderCollapse: "collapse", minWidth: 640 }}>
        <Box component="thead">
          <Box component="tr">
            {["", "Outrein", "Cloud assistants"].map((h) => (
              <Box component="th" key={h || "k"} sx={{ textAlign: "left", p: 2, fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", borderBottom: "1px solid var(--oh-separator)", bgcolor: "var(--oh-fill)" }}>
                {h}
              </Box>
            ))}
          </Box>
        </Box>
        <Box component="tbody">
          {ROWS.map((r) => (
            <Box component="tr" key={r.label}>
              <Box component="th" scope="row" sx={{ textAlign: "left", p: 2, fontSize: 15, fontWeight: 600, color: "var(--oh-label)", borderBottom: "1px solid var(--oh-separator)", width: "18%", verticalAlign: "top" }}>
                {r.label}
              </Box>
              <Box component="td" sx={{ p: 2, fontSize: 15, color: "var(--oh-label)", borderBottom: "1px solid var(--oh-separator)", verticalAlign: "top" }}>
                {r.outrein}
              </Box>
              <Box component="td" sx={{ p: 2, fontSize: 15, color: "var(--oh-label-2)", borderBottom: "1px solid var(--oh-separator)", verticalAlign: "top" }}>
                {r.cloud}
              </Box>
            </Box>
          ))}
        </Box>
      </Box>
      <Typography sx={{ p: 2, fontSize: 14, color: "var(--oh-label-3)" }}>
        Cloud assistants are excellent at many things. Outrein is for when you want the work to stay on this Mac.
      </Typography>
    </Box>
  );
}
