import React, { useState } from 'react';
import { Lock, Server, Film } from 'lucide-react';
import { isTauri } from '../lib/platform';

interface LoginScreenProps {
  initialServerUrl: string;
  onLogin: (username: string, password: string, serverUrl: string) => Promise<void>;
}

export function LoginScreen({ initialServerUrl, onLogin }: LoginScreenProps) {
  const [username, setUsername] = useState('Sm16');
  const [password, setPassword] = useState('');
  const [serverUrl, setServerUrl] = useState(initialServerUrl);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const desktopMode = isTauri();

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      await onLogin(username.trim(), password, serverUrl.trim());
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Connexion échouée');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="min-h-screen bg-canvas text-zinc-100 flex items-center justify-center p-4">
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
                  onChange={(e) => setServerUrl(e.target.value)}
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
                    onClick={() => setUsername(profile)}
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
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
                autoFocus
                placeholder="••••••••••••"
                className="w-full bg-canvas border border-border rounded-md pl-8 pr-3 py-2 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
              />
            </div>
          </div>

          {error && (
            <div className="text-xs text-red-400 bg-red-950/40 border border-red-900/60 rounded-md px-3 py-2">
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
  );
}
