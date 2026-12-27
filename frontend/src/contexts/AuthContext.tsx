import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  api,
  getStoredToken,
  setStoredToken,
  setUnauthorizedHandler,
} from '../api/client';
import type { User, UserRole } from '../types';

interface AuthContextValue {
  user: User | null;
  token: string | null;
  loading: boolean;
  sessionMessage: string | null;
  clearSessionMessage: () => void;
  login: (username: string, password: string) => Promise<User>;
  pinLogin: (pin: string) => Promise<User>;
  logout: (reason?: string) => void;
  refreshUser: () => Promise<void>;
  hasRole: (...roles: UserRole[]) => boolean;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [token, setToken] = useState<string | null>(() => getStoredToken());
  const [user, setUser] = useState<User | null>(null);
  const [loading, setLoading] = useState<boolean>(() => Boolean(getStoredToken()));
  const [sessionMessage, setSessionMessage] = useState<string | null>(null);

  const clearSession = useCallback(
    (reason?: string) => {
      setStoredToken(null);
      setToken(null);
      setUser(null);
      queryClient.clear();
      if (reason) {
        setSessionMessage(reason);
      }
    },
    [queryClient],
  );

  useEffect(() => {
    setUnauthorizedHandler(() => {
      clearSession('Phiên đăng nhập đã hết hạn hoặc tài khoản bị khóa. Vui lòng đăng nhập lại.');
    });
    return () => setUnauthorizedHandler(null);
  }, [clearSession]);

  useEffect(() => {
    let active = true;
    const existingToken = getStoredToken();
    if (!existingToken) {
      setLoading(false);
      return;
    }

    setLoading(true);
    api
      .me()
      .then((me) => {
        if (!active) return;
        setUser(me);
        setToken(existingToken);
      })
      .catch(() => {
        if (!active) return;
        setStoredToken(null);
        setToken(null);
        setUser(null);
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, []);

  const login = useCallback(
    async (username: string, password: string): Promise<User> => {
      const res = await api.login(username, password);
      setStoredToken(res.token);
      setToken(res.token);
      setUser(res.user);
      setSessionMessage(null);
      queryClient.clear();
      return res.user;
    },
    [queryClient],
  );

  const pinLogin = useCallback(
    async (pin: string): Promise<User> => {
      const res = await api.pinLogin(pin);
      setStoredToken(res.token);
      setToken(res.token);
      setUser(res.user);
      setSessionMessage(null);
      queryClient.clear();
      return res.user;
    },
    [queryClient],
  );

  const logout = useCallback(
    (reason?: string) => {
      clearSession(reason);
    },
    [clearSession],
  );

  const refreshUser = useCallback(async () => {
    if (!getStoredToken()) return;
    const me = await api.me();
    setUser(me);
  }, []);

  const hasRole = useCallback(
    (...roles: UserRole[]) => Boolean(user && roles.includes(user.role)),
    [user],
  );

  const clearSessionMessage = useCallback(() => setSessionMessage(null), []);

  const value = useMemo<AuthContextValue>(
    () => ({
      user,
      token,
      loading,
      sessionMessage,
      clearSessionMessage,
      login,
      pinLogin,
      logout,
      refreshUser,
      hasRole,
    }),
    [
      user,
      token,
      loading,
      sessionMessage,
      clearSessionMessage,
      login,
      pinLogin,
      logout,
      refreshUser,
      hasRole,
    ],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error('useAuth must be used inside AuthProvider');
  }
  return ctx;
}
