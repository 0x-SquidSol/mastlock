import type { ReactNode } from "react";

export const metadata = {
  title: "Mastlock",
  description: "Tie yourself to the mast. Paper hands pay diamond hands.",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body style={{ margin: 0, fontFamily: "system-ui, sans-serif" }}>{children}</body>
    </html>
  );
}
