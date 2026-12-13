import { useEffect, useState, type ReactNode } from "react";
import { Box, FormControlLabel, Switch, Typography } from "@mui/material";
import { api } from "../api";
import { useFeatures } from "../features";
import { notifyEnabled, setNotifyEnabled } from "../notify";

function Setting({
  id,
  checked,
  onChange,
  title,
  children,
}: {
  id: string;
  checked: boolean;
  onChange: (on: boolean) => void;
  title: string;
  children: ReactNode;
}) {
  return (
    <FormControlLabel
      sx={{ alignItems: "flex-start", m: 0, gap: 1.5 }}
      control={
        <Switch
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
          slotProps={{ input: { "aria-describedby": id } }}
        />
      }
      label={
        <Box sx={{ pt: 0.75 }}>
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>{title}</Typography>
          <Typography id={id} variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
            {children}
          </Typography>
        </Box>
      }
    />
  );
}

/** Settings › General: switches that shape the whole app. */
export function GeneralSection() {
  const { lab, setLab } = useFeatures();
  const [autoTitles, setAutoTitles] = useState(true);
  const [notifyOn, setNotifyOn] = useState(notifyEnabled);
  useEffect(() => {
    api
      .getAutoTitles()
      .then(setAutoTitles)
      .catch(() => {});
  }, []);
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5 }}>
      <Setting id="lab-switch-help" checked={lab} onChange={setLab} title="Show Lab and learning">
        Adds Models, Compare, Test, Runs and Lessons to the sidebar, and token views and run links to replies. Turning it
        off hides them and keeps everything they saved.
      </Setting>
      <Setting
        id="titles-switch-help"
        checked={autoTitles}
        onChange={(on) => {
          setAutoTitles(on);
          api.setAutoTitles(on).catch(() => setAutoTitles(!on));
        }}
        title="Name chats after the first reply"
      >
        The chat's model writes a short title once it has answered. Chats you rename keep your title.
      </Setting>
      <Setting
        id="notify-switch-help"
        checked={notifyOn}
        onChange={(on) => {
          setNotifyOn(on);
          setNotifyEnabled(on);
        }}
        title="Notify me when a reply finishes in the background"
      >
        Sends a macOS notification when a reply or agent run finishes while you are in another chat or another app.
        The chat also gets a dot in the sidebar.
      </Setting>
    </Box>
  );
}
