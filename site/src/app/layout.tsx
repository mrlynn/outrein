import { PipInk } from "../art/pip/PipInk";
import type { Metadata, Viewport } from "next";
import { AppRouterCacheProvider } from "@mui/material-nextjs/v16-appRouter";
import { ThemeProvider } from "@mui/material/styles";
import CssBaseline from "@mui/material/CssBaseline";
import { theme } from "@/theme";
import "./globals.css";

const SITE = process.env.NEXT_PUBLIC_SITE_URL ?? "https://outrein.com";

export const metadata: Metadata = {
  metadataBase: new URL(SITE),
  title: "Outrein: an agent harness for the models on your Mac",
  description:
    "Outrein is a native Mac app that runs open-weight models with its built-in engine, or from Ollama, LM Studio and MLX, inside a real agent harness: tools with approvals, projects, computer use, side-by-side compare and a lab to see how a model really behaves. Nothing leaves your Mac.",
  icons: {
    icon: [
      { url: "/favicon-32.png", sizes: "32x32", type: "image/png" },
      { url: "/favicon-16.png", sizes: "16x16", type: "image/png" },
      { url: "/favicon-48.png", sizes: "48x48", type: "image/png" },
      { url: "/favicon.ico" },
    ],
    apple: "/apple-touch-icon.png",
  },
  alternates: { canonical: "/" },
  openGraph: { title: "Outrein", description: "An agent harness for the models on your Mac.", images: ["/og.png"], url: SITE, siteName: "Outrein" },
  twitter: { card: "summary_large_image", images: ["/og.png"] },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#f4f9f9" },
    { media: "(prefers-color-scheme: dark)", color: "#0f1817" },
  ],
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" suppressHydrationWarning>
      <body>
        <AppRouterCacheProvider>
          <ThemeProvider theme={theme}>
            <CssBaseline enableColorScheme />
            <PipInk />
            {children}
          </ThemeProvider>
        </AppRouterCacheProvider>
      </body>
    </html>
  );
}
