import Button from './Button'
import { t } from './i18n'

/** Back, the same on every screen. Esc, Backspace, Alt+←, B and the mouse's side button do the same. */
export default function Back({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  return <Button icon="back" hint="b" data-back disabled={disabled} onClick={onClick}>{t('Back')}</Button>
}

/** Top of a dialog: Back on the left and the title. Stays in view when the content scrolls. */
export const DialogHead = ({ title, onBack }: { title: string; onBack: () => void }) => (
  <header className="head">
    <Back onClick={onBack} />
    <h2>{title}</h2>
  </header>
)
