import React, { useState } from 'react';
import { Hash, Plus, Trash2 } from 'lucide-react';
import type { KeywordTag } from '../types/api';

interface KeywordsManagerProps {
  keywords: KeywordTag[];
  onCreate: (label: string) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
}

export function KeywordsManager({ keywords, onCreate, onDelete }: KeywordsManagerProps) {
  const [label, setLabel] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = label.trim();
    if (!trimmed) return;
    setError(null);
    setBusy(true);
    try {
      await onCreate(trimmed);
      setLabel('');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur création mot-clé');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto p-6 max-w-2xl">
      <div className="mb-5">
        <h1 className="text-base font-semibold text-zinc-100">Mots-clés rapides cumulables</h1>
        <p className="text-xs text-zinc-400 mt-1">
          Cliquez plusieurs mots-clés à la suite sur une carte ou dans le panneau Détails pour
          assembler un titre automatiquement (ex. Double + Flip Reset → Double Flip Reset).
        </p>
      </div>

      <form onSubmit={handleSubmit} className="flex items-center gap-2 mb-5">
        <input
          type="text"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          placeholder="Ex. Flip Reset, Musty, Clutch..."
          maxLength={40}
          className="flex-1 bg-surface border border-border rounded-md px-3 py-2 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
        />
        <button
          type="submit"
          disabled={busy || !label.trim()}
          className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-50 text-xs font-semibold text-white"
        >
          <Plus className="w-3.5 h-3.5" />
          Ajouter
        </button>
      </form>

      {error && (
        <div className="mb-4 text-xs text-red-400 bg-red-950/40 border border-red-900/60 rounded-md px-3 py-2">
          {error}
        </div>
      )}

      <div className="bg-surface border border-border rounded-lg divide-y divide-border">
        {keywords.length === 0 ? (
          <div className="p-4 text-xs text-zinc-500">Aucun mot-clé configuré.</div>
        ) : (
          keywords.map((kw) => (
            <div key={kw.id} className="px-3.5 py-2.5 flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-2 text-xs text-zinc-200">
                <Hash className="w-3.5 h-3.5 text-zinc-500" />
                {kw.label}
              </span>
              <button
                type="button"
                onClick={() => onDelete(kw.id)}
                className="p-1 rounded text-zinc-500 hover:text-red-400 hover:bg-chrome"
                title="Supprimer"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
