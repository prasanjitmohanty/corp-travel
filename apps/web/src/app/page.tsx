import styles from "./page.module.css";

export default function Home() {
  return (
    <main className={styles.main}>
      <p className={styles.eyebrow}>CORP TRAVEL</p>
      <h1>One workspace. Every journey.</h1>
      <p>
        Your monorepo is ready: a Rust API, a Next.js web app, and a React Native
        mobile app for Android and iOS.
      </p>
      <ul className={styles.apps}>
        <li><strong>Backend</strong><span>Rust + Axum</span></li>
        <li><strong>Web</strong><span>Next.js + TypeScript</span></li>
        <li><strong>Mobile</strong><span>React Native + Expo</span></li>
      </ul>
      <p>Start building your corporate travel experience here.</p>
    </main>
  );
}
