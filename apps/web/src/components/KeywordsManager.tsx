import React, { useState } from 'react';
import { Check, Hash, Pencil, Plus, Trash2, X } from 'lucide-react';
import { formatError } from '../lib/api';
import type { KeywordTag } from '../types/api';

interface KeywordsManagerProps {
  keywords: KeywordTag[];
  onCreate: (label: string) => Promise<void>;
  onRename: (id: string, label: string) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
}

export function KeywordsManager({
  keywords,
  onCreate,
  onRename,
  onDelete,
}: KeywordsManagerProps) {
  const [label, setLabel] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingLabel, setEditingLabel] = useState('');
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
      setError(formatError(err, 'Erreur création mot-clé'));
    } finally {
      setBusy(false);
    }
  };

  const handleRenameSubmit = async (id: string) => {
    const trimmed = editingLabel.trim();
    if (!trimmed) {
      setEditingId(null);
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await onRename(id, trimmed);
      setEditingId(null);
    } catch (err) {
      setError(formatError(err, 'Erreur renommage mot-clé'));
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
          assembler un titre automatiquement (ex. Double + Flip Reset → Double Flip Reset). Un second
          clic sur un mot-clé déjà présent le retire.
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
              {editingId === kw.id ? (
                <div className="flex-1 flex items-center gap-1.5">
                  <input
                    type="text"
                    value={editingLabel}
                    onChange={(e) => setEditingLabel(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') handleRenameSubmit(kw.id);
                      if (e.key === 'Escape') setEditingId(null);
                    }}
                    autoFocus
                    maxLength={40}
                    className="flex-1 bg-canvas border border-border rounded px-2 py-1 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
                  />
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => handleRenameSubmit(kw.id)}
                    className="p-1 rounded text-emerald-400 hover:bg-chrome"
                    title="Enregistrer"
                  >
                    <Check className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingId(null)}
                    className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-chrome"
                    title="Annuler"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              ) : (
                <>
                  <span className="inline-flex items-center gap-2 text-xs text-zinc-200">
                    <Hash className="w-3.5 h-3.5 text-zinc-500" />
                    {kw.label}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => {
                        setEditingId(kw.id);
                        setEditingLabel(kw.label);
                        setError(null);
                      }}
                      className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-chrome"
                      title="Renommer"
                    >
                      <Pencil className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => onDelete(kw.id)}
                      className="p-1 rounded text-zinc-500 hover:text-red-400 hover:bg-chrome"
                      title="Supprimer"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
