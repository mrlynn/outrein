import { useId, useState } from "react";
import { Box, Link, Typography } from "@mui/material";
import type { CloudOffer } from "../api";
import { cssVar, space, typeScale } from "../design/tokens";
import { dollars } from "../ui/dollars";

/** What a yes to one job in the cloud costs and sends, said before the yes. */
export function CloudTerms({ offer }: { offer: CloudOffer }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const cost =
    offer.estimate == null
      ? "What it costs depends on how much it reads."
      : `My guess is ${dollars(offer.estimate)}, going by what this turn read.`;
  return (
    <Box sx={{ mt: `${space[2]}px`, fontSize: typeScale.small, color: cssVar.label2 }}>
      <Typography sx={{ fontSize: "inherit" }}>
        {offer.toName} runs in the cloud, on your {offer.provider} account. {cost}{" "}
        <Link
          component="button"
          type="button"
          aria-expanded={open}
          aria-controls={id}
          onClick={() => setOpen(!open)}
          sx={{ font: "inherit", verticalAlign: "baseline" }}
        >
          What gets sent?
        </Link>
      </Typography>
      <Box id={id} hidden={!open} component="ul" sx={{ m: 0, mt: `${space[1]}px`, pl: `${space[4]}px`, lineHeight: 1.6 }}>
        <li>
          This chat so far, {offer.messages} {offer.messages === 1 ? "message" : "messages"}, with its attachments, everything its tools
          found or read, and its project&apos;s instructions.
        </li>
        <li>Not what was read from your calendar, reminders and contacts, until you say yes to that too. What Pip already wrote about them is part of the chat.</li>
        <li>Any file it opens, and whatever its tools find, while it works on this job.</li>
        <li>{offer.memories ? "Your memories and About you, as you allowed in Settings." : "Not your memories or About you."}</li>
        <li>{offer.pastChats ? "Your other chats, when it looks back at them, as you allowed in Settings." : "Not your other chats."}</li>
        <li>
          Outrein asks {offer.provider} to use only hosts that keep none of it. Your next message goes back to the model this chat was using.
        </li>
      </Box>
    </Box>
  );
}
