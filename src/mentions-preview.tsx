import { useEffect, useState } from "react";
import type { Attachment, Message } from "./api";
import { Composer, ComposerModelButton, ComposerSummary } from "./components/Composer";
import { ScreenFrame } from "./components/frame";
import { MessageList } from "./components/MessageList";
import { MENTION_DRAFT, mentionChat, MENTIONS, readFixture } from "./mentions-fixture";
import { collectMentions } from "./ui/mentions";

const START: Record<string, string> = { mentions: "@", "mentions-search": "Tidy up @api", "mentions-picked": MENTION_DRAFT };

/** Typing `@` in a chat: the menu, a search, and a message with its mentions picked. */
export function MentionsPreview({ screen }: { screen: string }) {
  const [draft, setDraft] = useState(START[screen] ?? "@");
  const [files, setFiles] = useState<Attachment[]>([]);
  const [chat, setChat] = useState<Message[]>([]);
  useEffect(() => {
    void mentionChat().then(setChat);
    if (screen === "mentions-picked") void collectMentions(MENTION_DRAFT, [], { ...MENTIONS, read: readFixture }).then(setFiles);
  }, [screen]);
  return (
    <ScreenFrame
      title="How the app talks to the server"
      active
      column
      footer={
        <Composer
          value={draft}
          onChange={setDraft}
          onSend={() => {}}
          onStop={() => {}}
          busy={false}
          placeholder="Message qwen3:8b"
          files={files}
          onFilesChange={setFiles}
          mentions={MENTIONS}
          modelControl={<ComposerModelButton name="qwen3:8b" onClick={() => {}} />}
          accessories={<ComposerSummary summary="Tools on · 32k context · app">{null}</ComposerSummary>}
        />
      }
    >
      <MessageList
        messages={chat}
        streamingText={null}
        streamingModel=""
        awaiting={new Set()}
        notices={[]}
        onDecide={() => {}}
        onInspect={() => {}}
        onComparePrompt={() => {}}
      />
    </ScreenFrame>
  );
}
