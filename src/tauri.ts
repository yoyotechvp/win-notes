import { invoke } from '@tauri-apps/api/core'

export type Note = {
  id: string
  title: string
  content: string
  created_at: string
  updated_at: string
}

export async function listNotes(): Promise<Note[]> {
  return invoke<Note[]>('list_notes')
}

export async function searchNotes(query: string): Promise<Note[]> {
  return invoke<Note[]>('search_notes', { query })
}

export async function createNote(params?: {
  title?: string
  content?: string
}): Promise<Note> {
  return invoke<Note>('create_note', {
    title: params?.title ?? null,
    content: params?.content ?? null,
  })
}

export async function updateNote(params: {
  id: string
  title?: string
  content: string
}): Promise<Note> {
  return invoke<Note>('update_note', {
    id: params.id,
    title: params.title ?? null,
    content: params.content,
  })
}

export async function deleteNote(id: string): Promise<boolean> {
  return invoke<boolean>('delete_note', { id })
}

