import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { ToastStack, type ToastItem, type ToastTone } from "../components/ui/Toast";
import { redactSecrets } from "../lib/redact";

interface ToastApi {
  push: (tone: ToastTone, message: string) => void;
  success: (message: string) => void;
  error: (message: string) => void;
  info: (message: string) => void;
}

const MAX_TOASTS = 4;
const AUTO_DISMISS_MS = 3500;

const noop: ToastApi = {
  push: () => {},
  success: () => {},
  error: () => {},
  info: () => {},
};

const ToastContext = createContext<ToastApi>(noop);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const itemsRef = useRef<ToastItem[]>([]);
  const nextIdRef = useRef(1);
  const timersRef = useRef<Map<number, ReturnType<typeof setTimeout>>>(new Map());

  const dismiss = useCallback((id: number) => {
    const timer = timersRef.current.get(id);
    if (timer) {
      clearTimeout(timer);
      timersRef.current.delete(id);
    }
    setItems((prev) => {
      const next = prev.filter((item) => item.id !== id);
      itemsRef.current = next;
      return next;
    });
  }, []);

  const push = useCallback(
    (tone: ToastTone, message: string) => {
      const safeMessage = redactSecrets(message);
      const existing = itemsRef.current.find(
        (item) => item.tone === tone && item.message === safeMessage,
      );
      if (existing) {
        const oldTimer = timersRef.current.get(existing.id);
        if (oldTimer) clearTimeout(oldTimer);
        const timer = setTimeout(() => {
          timersRef.current.delete(existing.id);
          setItems((curr) => {
            const next = curr.filter((item) => item.id !== existing.id);
            itemsRef.current = next;
            return next;
          });
        }, AUTO_DISMISS_MS);
        timersRef.current.set(existing.id, timer);
        return;
      }

      const id = nextIdRef.current++;
      const timer = setTimeout(() => {
        timersRef.current.delete(id);
        setItems((curr) => {
          const next = curr.filter((item) => item.id !== id);
          itemsRef.current = next;
          return next;
        });
      }, AUTO_DISMISS_MS);
      timersRef.current.set(id, timer);

      const appended = [...itemsRef.current, { id, tone, message: safeMessage }];
      if (appended.length > MAX_TOASTS) {
        const evicted = appended.slice(0, appended.length - MAX_TOASTS);
        for (const item of evicted) {
          const oldTimer = timersRef.current.get(item.id);
          if (oldTimer) {
            clearTimeout(oldTimer);
            timersRef.current.delete(item.id);
          }
        }
      }
      const next = appended.slice(-MAX_TOASTS);
      itemsRef.current = next;
      setItems(next);
    },
    [],
  );

  useEffect(() => {
    const timers = timersRef.current;
    return () => {
      timers.forEach((timer) => clearTimeout(timer));
      timers.clear();
    };
  }, []);

  const api = useMemo<ToastApi>(
    () => ({
      push,
      success: (message) => push("success", message),
      error: (message) => push("error", message),
      info: (message) => push("info", message),
    }),
    [push],
  );

  return (
    <ToastContext.Provider value={api}>
      {children}
      <ToastStack items={items} onDismiss={dismiss} />
    </ToastContext.Provider>
  );
}

export function useToast(): ToastApi {
  return useContext(ToastContext);
}
