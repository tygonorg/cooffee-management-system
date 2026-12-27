import { useEffect, useRef, useState } from 'react';
import { api, getStoredToken } from '../api/client';
import type { RealtimeEventPayload } from '../types';

export type SseConnectionState = 'connecting' | 'connected' | 'reconnecting' | 'disconnected';

const SUBSCRIBED_EVENTS = [
  'order.created',
  'order.items_updated',
  'order.paid',
  'order.cancelled',
  'order.refunded',
  'kds.item_status_changed',
  'kds.order_status_changed',
  'product.status_changed',
  'shift.opened',
  'shift.closed',
  'shift.movement_created',
  'qr_order.created',
  'qr_order.reviewed',
] as const;

export function useRealtimeEvents(
  onEvent: (eventName: string, payload: RealtimeEventPayload) => void,
  enabled = true,
): SseConnectionState {
  const [state, setState] = useState<SseConnectionState>('disconnected');
  const handlerRef = useRef(onEvent);

  useEffect(() => {
    handlerRef.current = onEvent;
  }, [onEvent]);

  useEffect(() => {
    if (!enabled) {
      setState('disconnected');
      return;
    }

    const token = getStoredToken();
    if (!token) {
      setState('disconnected');
      return;
    }

    let disposed = false;
    let retryTimer: number | null = null;
    let attempt = 0;
    let source: EventSource | null = null;

    const connect = () => {
      if (disposed) return;
      setState(attempt === 0 ? 'connecting' : 'reconnecting');

      const es = new EventSource(api.kdsStreamUrl());
      source = es;

      const handleConnected = () => {
        if (disposed) return;
        attempt = 0;
        setState('connected');
      };

      es.addEventListener('connected', handleConnected);
      es.onopen = handleConnected;

      for (const name of SUBSCRIBED_EVENTS) {
        es.addEventListener(name, (raw) => {
          if (disposed) return;
          try {
            const parsed = JSON.parse((raw as MessageEvent<string>).data) as RealtimeEventPayload;
            handlerRef.current(name, parsed);
          } catch {
            handlerRef.current(name, {
              event: name,
              timestamp: new Date().toISOString(),
              data: {},
            });
          }
        });
      }

      es.onerror = () => {
        es.close();
        if (disposed) return;
        attempt += 1;
        setState('reconnecting');
        const delayMs = Math.min(10_000, 1000 * 2 ** Math.min(attempt - 1, 3));
        retryTimer = window.setTimeout(connect, delayMs);
      };
    };

    connect();

    return () => {
      disposed = true;
      if (retryTimer !== null) {
        window.clearTimeout(retryTimer);
      }
      source?.close();
    };
  }, [enabled]);

  return state;
}
