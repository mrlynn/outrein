import { useEffect, useRef, useState } from "react";
import { Snackbar } from "@mui/material";
import type { Ask } from "./link/link";
import { useLink, useMac } from "./link/LinkContext";
import { AskSheet } from "./screens/AskSheet";
import { ChatScreen } from "./screens/ChatScreen";
import { Pair } from "./screens/Pair";
import { Perch } from "./screens/Perch";
import { RoostScreen } from "./screens/RoostScreen";
import { useKeyboard } from "./useKeyboard";
import { useTextSize } from "./useTextSize";

export function App() {
  useKeyboard();
  useTextSize();
  const link = useLink();
  const { paired, asks, trouble, arrived } = useMac();
  const params = new URLSearchParams(location.search);
  const [chat, setChat] = useState<string | null>(params.get("chat"));
  const [roost, setRoost] = useState(params.has("roost"));
  const [asked, setAsk] = useState<Ask | null>(params.get("ask") ? (asks[0] ?? null) : null);
  // Pip lands before the first screen opens.
  const [landed, setLanded] = useState(paired);
  if (!paired && landed) setLanded(false);
  if (!paired && chat) setChat(null);
  if (!paired && roost) setRoost(false);
  // Shared from another app: go to it, once.
  const [met, setMet] = useState<string | null>(null);
  if (paired && landed && arrived && arrived !== met) {
    setMet(arrived);
    setChat(arrived);
  }
  // VoiceOver goes on from the top of a new screen, not from where the last button was.
  const phone = useRef<HTMLDivElement>(null);
  const first = useRef(true);
  useEffect(() => {
    if (first.current) return void (first.current = false);
    const main = phone.current?.querySelector("main");
    main?.setAttribute("tabindex", "-1");
    main?.focus({ preventScroll: true });
  }, [chat, roost, landed]);
  // Answered on the Mac meanwhile, or the Mac went away.
  const ask = asks.find((a) => a.id === asked?.id) ?? null;

  return (
    <div className="phone" ref={phone}>
      {!paired || !landed
        ? <Pair onLanded={() => setLanded(true)} />
        : chat
          ? <ChatScreen key={chat} id={chat} onBack={() => setChat(null)} onAsk={setAsk} />
          : roost
            ? <RoostScreen onBack={() => setRoost(false)} onChat={setChat} />
            : <Perch onAsk={setAsk} onChat={setChat} onRoost={() => setRoost(true)} />}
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
