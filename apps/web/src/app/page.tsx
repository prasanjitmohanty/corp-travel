import { TravelWorkspace } from "../components/TravelWorkspace";
import styles from "./page.module.css";

export default function Home() {
  return (
    <main className={styles.main}>
      <p className={styles.eyebrow}>CORP TRAVEL</p>
      <h1>One workspace. Every journey.</h1>
      <p>
        Unified corporate travel booking, dynamic policy enforcement, expense
        management, Duty of Care, and double-entry ERP accounting.
      </p>
      <TravelWorkspace />
    </main>
  );
}
