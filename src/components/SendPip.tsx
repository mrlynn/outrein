import { useState } from "react";
import { Box, Button, IconButton, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import { Pip } from "../art/pip/Pip";
import type { CallLink } from "../ui/callLink";

/** Over the message field while it holds a link to a call. */
export function CallOffer({ link, onSend, onDismiss }: { link: CallLink; onSend: () => void; onDismiss: () => void }) {
  return (
    <Box role="status" sx={{ m: 0.75, mb: 0, p: 1, pl: 1.25, borderRadius: "12px", bgcolor: "var(--oh-lamp-soft)", display: "flex", alignItems: "center", gap: 1 }}>
      <Pip state="listening" size={32} />
      <Typography sx={{ flex: 1, minWidth: 0, fontSize: 14, lineHeight: 1.4 }}>Shall I sit in on this {link.service} call?</Typography>
      <Button size="small" variant="contained" disableElevation onClick={onSend} sx={{ flexShrink: 0 }}>
        Send Pip
      </Button>
      <IconButton size="small" aria-label="Not now" onClick={onDismiss}>
        <CloseIcon sx={{ fontSize: 18 }} />
      </IconButton>
    </Box>
  );
}

/** What the person does in Pip's window. Shown until somebody is heard. */
export function SeatSteps({ name, service }: { name: string; service: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Box sx={{ mt: 2.5, textAlign: "left" }}>
      <Box component="ol" sx={{ m: 0, pl: 3, display: "grid", gap: 1, fontSize: 15, lineHeight: 1.45 }}>
        <li>
          In Pip's {service} window, type the name <b>{name}</b>.{" "}
          <Button size="small" sx={{ py: 0, minWidth: 0 }} onClick={() => void navigator.clipboard.writeText(name).then(() => setCopied(true))}>
            {copied ? "Copied" : "Copy it"}
          </Button>
        </li>
        <li>Press Join. If a page asks for a microphone or camera, go on without them.</li>
        <li>If there is a waiting room, somebody on the call lets Pip in.</li>
      </Box>
      <Typography sx={{ fontSize: 14, lineHeight: 1.45, color: "var(--oh-label-2)", mt: 1.5 }}>
        Then you can hide the window, but leave it open. It stays silent on this Mac. Pip leaves when you press Stop, or when nobody has spoken for 20 minutes.
      </Typography>
    </Box>
  );
}
