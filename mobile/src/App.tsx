import { useState } from "react";
import { Snackbar } from "@mui/material";
import type { Ask } from "./link/link";
import { useLink, useMac } from "./link/LinkContext";
import { AskSheet } from "./screens/AskSheet";
import { ChatScreen } from "./screens/ChatScreen";
import { Pair } from "./screens/Pair";
import { Perch } from "./screens/Perch";
import { useKeyboard } from "./useKeyboard";

export function App() {
  useKeyboard();
  const link = useLink();
  const { paired, asks, trouble } = useMac();
  const params = new URLSearchParams(location.search);
  const [chat, setChat] = useState<string | null>(params.get("chat"));
  const [asked, setAsk] = useState<Ask | null>(params.get("ask") ? (asks[0] ?? null) : null);
  // Pip lands before the first screen opens.
  const [landed, setLanded] = useState(paired);
  if (!paired && landed) setLanded(false);
  if (!paired && chat) setChat(null);
  // Answered on the Mac meanwhile, or the Mac went away.
  const ask = asks.find((a) => a.id === asked?.id) ?? null;

  return (
    <div className="phone">
      {!paired || !landed
        ? <Pair onLanded={() => setLanded(true)} />
        : chat
          ? <ChatScreen key={chat} id={chat} onBack={() => setChat(null)} onAsk={setAsk} />
          : <Perch onAsk={setAsk} onChat={setChat} />}
      <AskSheet
        ask={ask}
        onClose={() => setAsk(null)}
        onAnswered={(a) => {
          setAsk(null);
          setChat(a.chatId);
        }}
      />
      <Snackbar className="trouble" open={!!trouble} message={trouble} autoHideDuration={7000} onClose={(_, why) => why !== "clickaway" && link.seen()} />
    </div>
  );
}
