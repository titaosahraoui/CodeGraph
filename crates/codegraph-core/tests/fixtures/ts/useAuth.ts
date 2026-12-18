import { useCallback, useEffect, useState } from 'react';

/**
 * Manages authentication state and {@linkcode signIn} actions.
 */
export function useAuth(redirectTo: string) {
  const [user, setUser] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const login = useCallback(async (email: string) => {
    setLoading(true);
    const result = await signIn(email);
    setUser(result);
    setLoading(false);
  }, []);

  useEffect(function hydrateSession() {
    loadSession(redirectTo);
  }, [redirectTo]);

  return { user, loading, login, logout: () => setUser(null) };
}
