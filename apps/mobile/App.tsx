import { StatusBar } from 'expo-status-bar';
import { useState } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';
import type { FlightOfferDto, TravelerCheckinRequest } from '@corp-travel/api-client';

const SAMPLE_FLIGHT: FlightOfferDto = {
  offer_id: 'off_duffel_JFK_LHR_1',
  supplier_code: 'duffel_ndc',
  carrier_code: 'BA',
  flight_number: 'BA178',
  origin: 'JFK',
  destination: 'LHR',
  departure_at: '2026-12-20T18:00:00Z',
  arrival_at: '2026-12-21T06:00:00Z',
  cabin_class: 'economy',
  currency: 'USD',
  total_amount: '420.00',
  policy_status: 'in_policy',
};

export default function App() {
  const [checkinStatus, setCheckinStatus] = useState<string>('Not checked in');

  function handleSafeCheckin() {
    const payload: TravelerCheckinRequest = {
      status: 'safe',
      note: 'Checked in from mobile app',
    };
    setCheckinStatus(`Checked in: ${payload.status.toUpperCase()}`);
  }

  return (
    <View style={styles.container}>
      <View style={styles.content}>
        <Text style={styles.eyebrow}>CORP TRAVEL</Text>
        <Text style={styles.title}>Every journey, in your pocket.</Text>

        <View style={styles.card}>
          <Text style={styles.cardTitle}>
            Upcoming Flight · {SAMPLE_FLIGHT.flight_number}
          </Text>
          <Text style={styles.cardSubtitle}>
            {SAMPLE_FLIGHT.origin} → {SAMPLE_FLIGHT.destination} · {SAMPLE_FLIGHT.total_amount}{' '}
            {SAMPLE_FLIGHT.currency}
          </Text>
          <Text style={styles.badge}>
            {SAMPLE_FLIGHT.policy_status === 'in_policy' ? 'IN POLICY' : 'OUT OF POLICY'}
          </Text>
        </View>

        <Pressable style={styles.button} onPress={handleSafeCheckin}>
          <Text style={styles.buttonText}>Duty of Care: I&apos;m Safe Check-In</Text>
        </Pressable>
        <Text style={styles.statusText}>{checkinStatus}</Text>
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
    gap: 16,
  },
  eyebrow: {
    color: '#2563eb',
    fontSize: 14,
    fontWeight: '700',
    letterSpacing: 2,
  },
  title: {
    color: '#0f172a',
    fontSize: 32,
    fontWeight: '700',
  },
  card: {
    backgroundColor: '#ffffff',
    borderRadius: 12,
    padding: 16,
    borderWidth: 1,
    borderColor: '#e2e8f0',
    gap: 6,
  },
  cardTitle: {
    color: '#0f172a',
    fontSize: 18,
    fontWeight: '700',
  },
  cardSubtitle: {
    color: '#475569',
    fontSize: 15,
  },
  badge: {
    color: '#15803d',
    fontSize: 12,
    fontWeight: '700',
  },
  button: {
    backgroundColor: '#0f172a',
    borderRadius: 10,
    paddingVertical: 14,
    paddingHorizontal: 18,
    alignItems: 'center',
  },
  buttonText: {
    color: '#ffffff',
    fontSize: 15,
    fontWeight: '600',
  },
  statusText: {
    color: '#475569',
    fontSize: 14,
  },
});
