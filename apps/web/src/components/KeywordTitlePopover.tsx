import React, { useState } from 'react';
import { Check, Hash, Pencil, Plus, Settings2, Trash2, X } from 'lucide-react';
import { formatError } from '../lib/api';
import { hasKeywordInTitle, toggleKeywordInTitle } from '../lib/keywords';
import type { KeywordTag } from '../types/api';

interface KeywordTitlePopoverProps {
  initialTitle: string;
  keywords: KeywordTag[];
  onSave: (newTitle: string) => Promise<void>;
  onCreateKeyword: (label: string) => Promise<void>;
  onRenameKeyword: (id: string, label: string) => Promise<void>;
  onDeleteKeyword: (id: string) => Promise<void>;
  onClose: () => void;
}

export function KeywordTitlePopover({
  initialTitle,
  keywords,
  onSave,
  onCreateKeyword,
  onRenameKeyword,
  onDeleteKeyword,
  onClose,
}: KeywordTitlePopoverProps) {
  const [title, setTitle] = useState(initialTitle);
  const [saving, setSaving] = useState(false);

  // Inline keyword CRUD state
  const [managing, setManaging] = useState(false);
  const [newLabel, setNewLabel] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingLabel, setEditingLabel] = useState('');
  const [kwBusy, setKwBusy] = useState(false);
  const [kwError, setKwError] = useState<string | null>(null);

  const handleToggleKeyword = (label: string) => {
    setTitle((prev) => toggleKeywordInTitle(prev, label));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = title.trim();
    if (!trimmed) return;
    setSaving(true);
    try {
      await onSave(trimmed);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  const handleCreateKw = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newLabel.trim();
    if (!trimmed) return;
    setKwError(null);
    setKwBusy(true);
    try {
      await onCreateKeyword(trimmed);
      setNewLabel('');
    } catch (err) {
      setKwError(formatError(err, 'Erreur ajout mot-clé'));
    } finally {
      setKwBusy(false);
    }
  };

  const handleRenameKw = async (id: string) => {
    const trimmed = editingLabel.trim();
    if (!trimmed) {
      setEditingId(null);
      return;
    }
    setKwError(null);
    setKwBusy(true);
    try {
      await onRenameKeyword(id, trimmed);
      setEditingId(null);
    } catch (err) {
      setKwError(formatError(err, 'Erreur renommage mot-clé'));
    } finally {
      setKwBusy(false);
    }
  };

  const handleDeleteKw = async (id: string) => {
    setKwError(null);
    setKwBusy(true);
    try {
      await onDeleteKeyword(id);
    } catch (err) {
      setKwError(formatError(err, 'Erreur suppression mot-clé'));
    } finally {
      setKwBusy(false);
    }
  };

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className="absolute left-0 right-0 top-full mt-1 z-30 bg-chrome border border-border rounded-lg p-3 shadow-xl space-y-2.5"
    >
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-medium text-zinc-400 flex items-center gap-1">
          <Hash className="w-3 h-3" />
          Constructeur de titre rapide
        </span>
        <button
          type="button"
          onClick={onClose}
          className="text-zinc-500 hover:text-zinc-200 p-0.5"
          title="Fermer"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-2.5">
        <div className="flex items-center gap-1.5">
          <div className="relative flex-1 min-w-0">
            <input
              type="text"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') onClose();
              }}
              autoFocus
              placeholder="Titre du clip..."
              className="w-full bg-canvas border border-border rounded-md pl-2.5 pr-7 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
            />
            {title.length > 0 && (
              <button
                type="button"
                onClick={() => setTitle('')}
                className="absolute right-1.5 top-1/2 -translate-y-1/2 p-0.5 rounded text-zinc-500 hover:text-zinc-200 hover:bg-surface-hover"
                title="Vider le champ"
              >
                <X className="w-3 h-3" />
              </button>
            )}
          </div>
          <button
            type="submit"
            disabled={saving || !title.trim()}
            className="p-1.5 rounded-md bg-accent hover:bg-accent-hover text-white disabled:opacity-50 shrink-0"
            title="Enregistrer (Entrée)"
          >
            <Check className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-1">
          {keywords.map((kw) => {
            const active = hasKeywordInTitle(title, kw.label);
            return (
              <button
                key={kw.id}
                type="button"
                onClick={() => handleToggleKeyword(kw.label)}
                className={`px-2 py-1 rounded-md border text-[11px] transition-colors ${
                  active
                    ? 'bg-accent-subtle border-accent text-zinc-100 font-medium'
                    : 'bg-surface hover:bg-surface-hover border-border text-zinc-300 hover:text-zinc-100'
                }`}
                title={active ? `Retirer « ${kw.label} »` : `Ajouter « ${kw.label} »`}
              >
                {active ? '✓ ' : '+ '}
                {kw.label}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => {
              setManaging((v) => !v);
              setKwError(null);
            }}
            className={`inline-flex items-center gap-1 px-2 py-1 rounded-md border text-[11px] transition-colors ${
              managing
                ? 'bg-surface-hover border-zinc-500 text-zinc-100'
                : 'bg-canvas hover:bg-surface border-dashed border-border text-zinc-400 hover:text-zinc-200'
            }`}
            title="Gérer les mots-clés rapides"
          >
            <Settings2 className="w-3 h-3" />
            Gérer
          </button>
        </div>
      </form>

      {managing && (
        <div className="pt-2 border-t border-border space-y-2">
          <form onSubmit={handleCreateKw} className="flex items-center gap-1">
            <input
              type="text"
              value={newLabel}
              onChange={(e) => setNewLabel(e.target.value)}
              placeholder="Nouveau mot-clé..."
              maxLength={40}
              className="flex-1 min-w-0 bg-canvas border border-border rounded px-2 py-1 text-[11px] text-zinc-100 focus:outline-none focus:border-zinc-500"
            />
            <button
              type="submit"
              disabled={kwBusy || !newLabel.trim()}
              className="inline-flex items-center gap-0.5 px-2 py-1 rounded bg-accent hover:bg-accent-hover disabled:opacity-50 text-[11px] text-white"
              title="Ajouter"
            >
              <Plus className="w-3 h-3" />
            </button>
          </form>

          {kwError && <p className="text-[11px] text-red-400">{kwError}</p>}

          {keywords.length > 0 && (
            <div className="max-h-36 overflow-y-auto space-y-1">
              {keywords.map((kw) => (
                <div
                  key={kw.id}
                  className="flex items-center justify-between gap-1 px-1.5 py-1 rounded bg-canvas border border-border/70 text-[11px]"
                >
                  {editingId === kw.id ? (
                    <>
                      <input
                        type="text"
                        value={editingLabel}
                        onChange={(e) => setEditingLabel(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            handleRenameKw(kw.id);
                          }
                          if (e.key === 'Escape') setEditingId(null);
                        }}
                        autoFocus
                        maxLength={40}
                        className="flex-1 min-w-0 bg-surface border border-border rounded px-1.5 py-0.5 text-[11px] text-zinc-100"
                      />
                      <button
                        type="button"
                        disabled={kwBusy}
                        onClick={() => handleRenameKw(kw.id)}
                        className="p-0.5 text-emerald-400 hover:text-emerald-300"
                        title="Valider"
                      >
                        <Check className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => setEditingId(null)}
                        className="p-0.5 text-zinc-500 hover:text-zinc-200"
                        title="Annuler"
                      >
                        <X className="w-3 h-3" />
                      </button>
                    </>
                  ) : (
                    <>
                      <span className="truncate text-zinc-300">{kw.label}</span>
                      <div className="flex items-center gap-0.5 shrink-0">
                        <button
                          type="button"
                          onClick={() => {
                            setEditingId(kw.id);
                            setEditingLabel(kw.label);
                            setKwError(null);
                          }}
                          className="p-0.5 text-zinc-500 hover:text-zinc-200"
                          title="Renommer"
                        >
                          <Pencil className="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          disabled={kwBusy}
                          onClick={() => handleDeleteKw(kw.id)}
                          className="p-0.5 text-zinc-500 hover:text-red-400"
                          title="Supprimer"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      </div>
                    </>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
