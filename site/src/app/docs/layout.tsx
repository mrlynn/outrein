import { Box } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { DocsShell } from "@/components/docs/DocsShell";

export default function DocsLayout({ children }: { children: React.ReactNode }) {
  return (
    <>
      <Nav wide />
      <Box component="main">
        <DocsShell>{children}</DocsShell>
      </Box>
      <Footer />
    </>
  );
}
