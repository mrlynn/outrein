/** Where the buttons go. Set NEXT_PUBLIC_DOWNLOAD_URL on Vercel once there is a public build. */
export const DOWNLOAD_URL = process.env.NEXT_PUBLIC_DOWNLOAD_URL ?? "https://github.com/mrlynn/outrein/releases/latest";
export const SOURCE_URL = process.env.NEXT_PUBLIC_SOURCE_URL ?? "https://github.com/mrlynn/outrein";
export const BREW_INSTALL = "brew install --cask mrlynn/outrein/outrein";
