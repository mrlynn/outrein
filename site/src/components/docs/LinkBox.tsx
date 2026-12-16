"use client";
import NextLink from "next/link";
import { Box, type BoxProps } from "@mui/material";

/** A Box that is a Next.js link. Server components can't hand NextLink to MUI's `component`. */
export function LinkBox({ href, ...rest }: Omit<BoxProps<"a">, "component"> & { href: string }) {
  return <Box component={NextLink} href={href} {...rest} />;
}
