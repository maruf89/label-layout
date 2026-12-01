// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

vi.mock('../lib/thumbs', () => ({ thumbnail: () => new Promise(() => {}) }))

import { WhitespaceDialog } from './WhitespaceEditor'

afterEach(cleanup)

const setup = () => {
  const onSave = vi.fn(), onCancel = vi.fn()
  render(<WhitespaceDialog title="White space" path="/x.pdf" artW={60} artH={40} cellW={60} cellH={40}
    initial={{ top: 1, right: 1, bottom: 1, left: 1 }} onSave={onSave} onCancel={onCancel} />)
  return { onSave, onCancel }
}

describe('white space dialog', () => {
  it('Cancel discards what was typed and saves nothing', () => {
    const { onSave, onCancel } = setup()
    fireEvent.change(screen.getByPlaceholderText('mixed'), { target: { value: '3' } })
    fireEvent.click(screen.getByText('Cancel'))
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect(onSave).not.toHaveBeenCalled()
  })

  it('Escape cancels too', () => {
    const { onSave, onCancel } = setup()
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect(onSave).not.toHaveBeenCalled()
  })

  it('Apply saves the edited values', () => {
    const { onSave } = setup()
    fireEvent.change(screen.getByPlaceholderText('mixed'), { target: { value: '3' } })
    fireEvent.click(screen.getByText('Apply'))
    expect(onSave).toHaveBeenCalledWith({ top: 3, right: 3, bottom: 3, left: 3 })
  })

  it('Apply without edits saves the original values', () => {
    const { onSave } = setup()
    fireEvent.click(screen.getByText('Apply'))
    expect(onSave).toHaveBeenCalledWith({ top: 1, right: 1, bottom: 1, left: 1 })
  })
})
