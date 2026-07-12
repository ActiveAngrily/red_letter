import type { Metadata } from "next";
import { Merriweather, Inter, Lora } from "next/font/google";
import "./globals.css";
import Navigation from "@/components/Navigation";
import { ThemeProvider } from "@/components/ThemeProvider";
import { getLoggedInUser } from "@/app/auth/actions";

const inter = Inter({
  variable: "--font-sans",
  subsets: ["latin"],
});

const merriweather = Merriweather({
  variable: "--font-headline",
  subsets: ["latin"],
  weight: ["300", "400", "700", "900"],
});

const lora = Lora({
  variable: "--font-body",
  subsets: ["latin"],
});

export const metadata: Metadata = {
  title: "Red Letter",
  description: "A highly polished, responsive news web app.",
  icons: {
    icon: [
      { url: '/logo_redletter/logo-light.svg', media: '(prefers-color-scheme: light)' },
      { url: '/logo_redletter/logo-dark.svg', media: '(prefers-color-scheme: dark)' },
    ],
  },
};

export default async function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  const rawUser = await getLoggedInUser();
  const user = rawUser ? JSON.parse(JSON.stringify(rawUser)) : null;

  return (
    <html
      lang="en"
      className={`${inter.variable} ${merriweather.variable} ${lora.variable} h-full antialiased`}
      suppressHydrationWarning
    >
      <body className="min-h-full flex flex-col font-sans bg-background text-foreground transition-colors duration-300">
        <ThemeProvider attribute="class" defaultTheme="system" enableSystem>
          <Navigation initialUser={user} />
          {children}
        </ThemeProvider>
      </body>
    </html>
  );
}
