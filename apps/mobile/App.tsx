import { StatusBar } from 'expo-status-bar';
import { StyleSheet, Text, View } from 'react-native';

export default function App() {
  return (
    <View style={styles.container}>
      <View style={styles.content}>
        <Text style={styles.eyebrow}>CORP TRAVEL</Text>
        <Text style={styles.title}>Every journey, in your pocket.</Text>
        <Text style={styles.description}>
          Your React Native app is ready for Android and iOS. Start building your
          corporate travel experience here.
        </Text>
      </View>
      <StatusBar style="dark" />
    </View>
  );
}

const styles = StyleSheet.create({
  container: {
    flex: 1,
    backgroundColor: '#f8fafc',
    justifyContent: 'center',
  },
  content: {
    padding: 24,
    gap: 20,
  },
  eyebrow: {
    color: '#2563eb',
    fontSize: 14,
    fontWeight: '700',
    letterSpacing: 2,
  },
  title: {
    color: '#0f172a',
    fontSize: 36,
    fontWeight: '700',
  },
  description: {
    color: '#475569',
    fontSize: 18,
    lineHeight: 28,
  },
});
