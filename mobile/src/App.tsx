import { useState } from "react";
import type { Ask } from "./link/link";
import { useMac } from "./link/LinkContext";
import { AskSheet } from "./screens/AskSheet";
import { ChatScreen } from "./screens/ChatScreen";
import { Pair } from "./screens/Pair";
import { Perch } from "./screens/Perch";
import { useKeyboard } from "./useKeyboard";

export function App() {
  useKeyboard();
  const { paired, asks } = useMac();
  const params = new URLSearchParams(location.search);
  const [chat, setChat] = useState<string | null>(params.get("chat"));
  const [ask, setAsk] = useState<Ask | null>(params.get("ask") ? (asks[0] ?? null) : null);
  if (!paired) return <div className="phone"><Pair /></div>;
  return (
    <div className="phone">
      {chat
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
    </div>
  );
}
