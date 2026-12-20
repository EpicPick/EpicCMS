import type { CSSProperties, ReactNode } from 'react';
import { connection } from 'next/server';
import { config } from '../lib/cms';
import { publishedTheme } from '../../../framework-theme';
import './styles.css';
import '../../../framework-theme.css';

export const metadata = { title: 'Atelier — exemple Next.js' };

export default async function Layout({ children }: { children: ReactNode }) {
  await connection();
  const { cms, space, locale, token } = config();
  const theme = await publishedTheme(cms, space, locale, token);
  return (
    <html lang={locale} className={theme?.classes} style={theme?.style as CSSProperties | undefined}>
      <body>
        <header className="site-header"><a href="/">Exemple Next.js</a></header>
        <main>{children}</main>
        <footer className="site-footer">Contenus servis par EpicCMS</footer>
      </body>
    </html>
  );
}
