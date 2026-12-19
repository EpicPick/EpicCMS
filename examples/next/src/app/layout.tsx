import type { ReactNode } from 'react';
import './styles.css';

export const metadata = { title: 'Atelier — exemple Next.js' };

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <html lang="fr">
      <body>
        <header className="site-header"><a href="/">Exemple Next.js</a></header>
        <main>{children}</main>
        <footer className="site-footer">Contenus servis par EpicCMS</footer>
      </body>
    </html>
  );
}
