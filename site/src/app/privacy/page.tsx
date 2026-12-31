import type { ReactNode } from "react";
import { Box, Link, Typography } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { SOURCE_URL } from "@/lib/links";

const title = "Privacy · Outrein";
const description = "What Outrein on your iPhone and your Mac keeps, where it goes, and what nobody else can see.";

export const metadata = {
  title,
  description,
  alternates: { canonical: "/privacy" },
  openGraph: { title, description, url: "/privacy", siteName: "Outrein", images: ["/og.png"] },
};

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Box component="section" sx={{ mt: 5, "& p": { mt: 1.5 }, "& ul": { mt: 1.5, mb: 0, pl: 3, display: "grid", gap: 1 } }}>
      <Typography component="h2" variant="h2" sx={{ fontSize: 28 }}>{title}</Typography>
      {children}
    </Box>
  );
}

export default function PrivacyPage() {
  return (
    <>
      <Nav />
      <Box component="main" sx={{ maxWidth: 720, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 6, md: 9 }, fontSize: 17, lineHeight: 1.6 }}>
        <Typography component="h1" variant="h1" sx={{ fontSize: "clamp(34px, 5vw, 52px)" }}>Your chats are yours.</Typography>
        <Typography sx={{ mt: 1.5, fontSize: 19, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
          Outrein has no account, no ads and no tracking. The people who make it can’t see your chats, on the Mac or on the phone.
        </Typography>

        <Part title="Outrein on your iPhone">
          <p>The phone app is a window onto Outrein on your own Mac. The two talk directly over an encrypted link, and only they can read what they say.</p>
          <ul>
            <li><b>Kept on the phone:</b> the name and network addresses of your Mac, a key that proves it is your phone, notes that wait for your Mac, who you last picked to answer, and a copy of up to twelve recent chats. The copy isn’t in your backups.</li>
            <li><b>Sent to your Mac:</b> what you write, the photos and files you add, your answers to what Pip asks, which chat you open, and the phone’s name.</li>
            <li><b>Shared from other apps:</b> what you give to Pip in the share sheet waits on the phone, and goes to your Mac when you next open Outrein.</li>
            <li><b>Photos</b> are made smaller on the phone first, without the place they were taken. The phone deletes its copy once your Mac has it.</li>
            <li><b>Sent to us:</b> nothing.</li>
            <li><b>The camera</b> reads the code on your Mac, and takes a photo when you choose to. Nothing else is seen or kept.</li>
            <li><b>The microphone</b> is open only while you dictate. The iPhone writes down what you say by itself, and the sound isn’t kept or sent. The words go to your Mac when you send them.</li>
            <li><b>Reading aloud:</b> your Mac can make the voice, and sends the sound to your phone over the same encrypted link.</li>
            <li><b>Face ID</b> is checked by the phone. Outrein only learns whether it was you.</li>
          </ul>
          <p>Choose <b>Forget this Mac</b> in the app, or remove the phone on your Mac, and the phone deletes your Mac’s details and the chats it kept.</p>
        </Part>

        <Part title="Away from home">
          <p>If you turn on <b>Reach this Mac without Tailscale</b>, a relay helps the two find each other and may carry what they say, still encrypted. Whoever runs that relay can’t read it. They can see which two devices talk, when, how much, and their internet addresses. The usual relays are run by n0, the makers of iroh, and you can name your own. It is off until you turn it on.</p>
          <p>If you use Tailscale, that is an app of its own, with its own privacy policy.</p>
        </Part>

        <Part title="Who answers">
          <p>Replies are written by the model you picked in Outrein on your Mac. Most run on your Mac or on your own network, and then your words stay there. If you connected a cloud provider on your Mac and a chat uses it, that provider gets what is said in the chat, also when you write it on the phone. The phone never offers cloud models, and the line under a chat’s title says when one is used.</p>
        </Part>

        <Part title="Outrein on your Mac">
          <p>
            Everything is in one folder on your Mac. <Link href="/docs/settings-and-privacy">Settings and privacy</Link> lists each thing that reaches the internet. Sharing how you use Outrein is off unless you turn it on, and <Link href="/docs/usage-sharing">Usage sharing</Link> shows exactly what it sends. The phone app doesn’t have it.
          </p>
        </Part>

        <Part title="Questions">
          <p>
            Outrein is open source, so you can <Link href={SOURCE_URL}>check all of this</Link>. Ask anything in <Link href={`${SOURCE_URL}/issues`}>an issue on GitHub</Link>, and leave personal details out of it, since issues are public.
          </p>
          <Typography component="p" sx={{ color: "var(--oh-label-2)", fontSize: 15 }}>Last changed on December 27, 2026.</Typography>
        </Part>
      </Box>
      <Footer weatherCredit={false} />
    </>
  );
}
