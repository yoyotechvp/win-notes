import { useEffect, useMemo, useRef, useState } from 'react'
import {
  createNote,
  deleteNote,
  listNotes,
  searchNotes,
  type Note,
  updateNote,
} from './tauri'

function formatTime(iso: string): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  return d.toLocaleString()
}

export default function App() {
  const [notes, setNotes] = useState<Note[]>([])
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [draft, setDraft] = useState('')
  const lastSavedRef = useRef<{ id: string; content: string } | null>(null)
  const saveTimerRef = useRef<number | null>(null)
  const searchTimerRef = useRef<number | null>(null)

  const selected = useMemo(
    () => notes.find((n) => n.id === selectedId) ?? null,
    [notes, selectedId],
  )

  async function refresh(nextQuery: string) {
    const items = nextQuery.trim()
      ? await searchNotes(nextQuery)
      : await listNotes()

    setNotes(items)
    setSelectedId((prev) => {
      if (prev && items.some((n) => n.id === prev)) return prev
      return items[0]?.id ?? null
    })
  }

  useEffect(() => {
    void refresh('')
  }, [])

  useEffect(() => {
    if (searchTimerRef.current) window.clearTimeout(searchTimerRef.current)
    searchTimerRef.current = window.setTimeout(() => {
      void refresh(query)
    }, 150)
    return () => {
      if (searchTimerRef.current) window.clearTimeout(searchTimerRef.current)
    }
  }, [query])

  useEffect(() => {
    if (!selected) {
      setDraft('')
      lastSavedRef.current = null
      return
    }
    setDraft(selected.content)
    lastSavedRef.current = { id: selected.id, content: selected.content }
  }, [selected?.id])

  useEffect(() => {
    if (!selectedId) return

    const last = lastSavedRef.current
    if (last && last.id === selectedId && last.content === draft) return

    if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current)
    saveTimerRef.current = window.setTimeout(async () => {
      try {
        const updated = await updateNote({ id: selectedId, content: draft })
        lastSavedRef.current = { id: updated.id, content: updated.content }
        setNotes((prev) => prev.map((n) => (n.id === updated.id ? updated : n)))
      } catch (err) {
        console.error(err)
      }
    }, 500)

    return () => {
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current)
    }
  }, [draft, selectedId])

  async function onNew() {
    try {
      setQuery('')
      const created = await createNote({ content: '' })
      await refresh('')
      setSelectedId(created.id)
    } catch (err) {
      console.error(err)
    }
  }

  async function onDelete(id: string) {
    try {
      await deleteNote(id)
      await refresh(query)
    } catch (err) {
      console.error(err)
    }
  }

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="sidebarTop">
          <input
            className="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search…"
            aria-label="Search notes"
          />
          <button className="primary" onClick={onNew} type="button">
            New
          </button>
        </div>

        <div className="list" role="list">
          {notes.map((n) => (
            <div
              key={n.id}
              className={n.id === selectedId ? 'item itemActive' : 'item'}
              role="listitem"
              tabIndex={0}
              onClick={() => setSelectedId(n.id)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') setSelectedId(n.id)
              }}
            >
              <div className="itemRow">
                <div className="itemTitle">{n.title || 'Untitled'}</div>
                <button
                  className="ghost"
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation()
                    void onDelete(n.id)
                  }}
                  aria-label="Delete note"
                  title="Delete"
                >
                  ×
                </button>
              </div>
              <div className="itemMeta">{formatTime(n.updated_at)}</div>
            </div>
          ))}

          {notes.length === 0 ? (
            <div className="empty">No notes yet.</div>
          ) : null}
        </div>
      </aside>

      <main className="editor">
        {selected ? (
          <>
            <div className="editorTop">
              <div className="editorTitle">{selected.title}</div>
              <div className="editorMeta">Updated {formatTime(selected.updated_at)}</div>
            </div>
            <textarea
              className="textarea"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder="Write something…"
              spellCheck
            />
          </>
        ) : (
          <div className="placeholder">Create a note to start.</div>
        )}
      </main>
    </div>
  )
}
