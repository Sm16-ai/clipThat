import React, { useEffect, useRef, useState } from 'react';
import { Lock, Server, Film, Minus, X } from 'lucide-react';
import { formatError } from '../lib/api';
import { desktop, isTauri } from '../lib/platform';

interface LoginScreenProps {
  initialServerUrl: string;
  onLogin: (username: string, password: string, serverUrl: string) => Promise<void>;
}

export function LoginScreen({ initialServerUrl, onLogin }: LoginScreenProps) {
  const [username, setUsername] = useState('Sm16');
  const [password, setPassword] = useState('');
  const [serverUrl, setServerUrl] = useState(initialServerUrl);
  const [serverUrlTouched, setServerUrlTouched] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const passwordInputRef = useRef<HTMLInputElement>(null);
  const desktopMode = isTauri();

  useEffect(() => {
    if (!serverUrlTouched && initialServerUrl) {
      setServerUrl(initialServerUrl);
    }
  }, [initialServerUrl, serverUrlTouched]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (loading) return;
    setError(null);
    setLoading(true);
    try {
      await onLogin(username.trim(), password, serverUrl.trim());
    } catch (err) {
      setError(formatError(err, 'Connexion échouée'));
      window.setTimeout(() => {
        passwordInputRef.current?.focus();
        passwordInputRef.current?.select();
      }, 0);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="min-h-screen bg-canvas text-zinc-100 flex flex-col">
      {desktopMode && (
        <div
          data-tauri-drag-region
          className="h-9 bg-chrome border-b border-border px-3 flex items-center justify-between select-none shrink-0"
        >
          <span className="text-[11px] font-medium text-zinc-400">Clip That</span>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => desktop.minimizeWindow()}
              className="p-1 rounded text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
              title="Réduire"
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => desktop.closeToTray()}
              className="p-1 rounded text-zinc-400 hover:text-white hover:bg-red-700/80"
              title="Fermer dans le System Tray"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      <div className="flex-1 flex items-center justify-center p-4">
        <div className="w-full max-w-sm bg-surface border border-border rounded-lg p-6">
          <div className="flex items-center gap-2.5 mb-6">
            <div className="w-8 h-8 rounded-md bg-accent flex items-center justify-center text-white">
              <Film className="w-4 h-4" />
            </div>
            <div>
              <h1 className="text-sm font-semibold tracking-tight text-zinc-100">Clip That</h1>
              <p className="text-xs text-zinc-400">Accès privé Sm16 &amp; Tm26</p>
            </div>
          </div>

          <form onSubmit={handleSubmit} className="space-y-4">
            {desktopMode && (
              <div>
                <label className="block text-xs font-medium text-zinc-400 mb-1.5">
                  URL du serveur
                </label>
                <div className="relative">
                  <Server className="w-3.5 h-3.5 text-zinc-500 absolute left-3 top-1/2 -translate-y-1/2" />
                  <input
                    type="url"
                    value={serverUrl}
                    onChange={(e) => {
                      setServerUrlTouched(true);
                      setServerUrl(e.target.value);
                      if (error) setError(null);
                    }}
                    required
                    placeholder="https://clips.mon-domaine.fr"
                    className="w-full bg-canvas border border-border rounded-md pl-8 pr-3 py-2 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
                  />
                </div>
              </div>
            )}

            <div>
              <label className="block text-xs font-medium text-zinc-400 mb-1.5">Profil</label>
              <div className="grid grid-cols-2 gap-2">
                {(['Sm16', 'Tm26'] as const).map((profile) => {
                  const active = username.toLowerCase() === profile.toLowerCase();
                  return (
                    <button
                      key={profile}
                      type="button"
                      onClick={() => {
                        setUsername(profile);
                        if (error) setError(null);
                      }}
                      className={`py-2 px-3 rounded-md text-xs font-medium border transition-colors ${
                        active
                          ? 'bg-accent-subtle border-accent text-zinc-100'
                          : 'bg-canvas border-border text-zinc-400 hover:text-zinc-200 hover:bg-surface-hover'
                      }`}
                    >
                      {profile}
                    </button>
                  );
                })}
              </div>
            </div>

            <div>
              <label className="block text-xs font-medium text-zinc-400 mb-1.5">
                Mot de passe
              </label>
              <div className="relative">
                <Lock className="w-3.5 h-3.5 text-zinc-500 absolute left-3 top-1/2 -translate-y-1/2" />
                <input
                  ref={passwordInputRef}
                  type="password"
                  value={password}
                  onChange={(e) => {
                    setPassword(e.target.value);
                    if (error) setError(null);
                  }}
                  required
                  autoFocus
                  placeholder="••••••••••••"
                  className="w-full bg-canvas border border-border rounded-md pl-8 pr-3 py-2 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
                />
              </div>
            </div>

            {error && (
              <div
                role="alert"
                className="text-xs text-red-400 bg-red-950/40 border border-red-900/60 rounded-md px-3 py-2"
              >
                {error}
              </div>
            )}

            <button
              type="submit"
              disabled={loading}
              className="w-full py-2 px-4 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-50 text-xs font-semibold text-white transition-colors"
            >
              {loading ? 'Connexion...' : 'Se connecter'}
            </button>
          </form>
        </div>
      </div>
    </div>
  );
}
