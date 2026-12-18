import { useEffect, useState } from 'react'

import { cn } from '@/lib/utils'

type TocItem = { id: string; label: string; level: 1 | 2 }

export function DocsToc({ containerId }: { containerId: string }) {
  const [items, setItems] = useState<TocItem[]>([])
  const [active, setActive] = useState<string | null>(null)

  useEffect(() => {
    const root = document.getElementById(containerId)
    if (!root) return
    const headings = Array.from(root.querySelectorAll<HTMLElement>('h2[id], h3[id]'))
    setItems(
      headings.map((heading) => ({
        id: heading.id,
        label: (heading.textContent ?? '').replace(/#$/, '').trim(),
        level: heading.tagName === 'H3' ? 2 : 1,
      })),
    )
    if (headings.length === 0) return
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)
        if (visible[0]) setActive(visible[0].target.id)
      },
      { rootMargin: '0px 0px -60% 0px' },
    )
    headings.forEach((heading) => observer.observe(heading))
    return () => observer.disconnect()
  }, [containerId])

  if (items.length === 0) return null

  return (
    <aside aria-label="On this page" className="hidden self-stretch xl:block xl:border-l xl:border-border xl:pl-6 xl:pr-6">
      <div className="sticky top-24">
        <p className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">On this page</p>
        <ul className="mt-3 border-l border-border">
          {items.map((item) => (
            <li key={item.id}>
              <a
                href={`#${item.id}`}
                aria-current={active === item.id ? 'true' : undefined}
                className={cn(
                  '-ml-px block border-l py-1 text-sm transition-colors duration-[120ms] ease-vb',
                  item.level === 2 ? 'pl-6' : 'pl-3',
                  active === item.id
                    ? 'border-primary text-primary'
                    : 'border-transparent text-muted-foreground hover:text-foreground',
                )}
              >
                {item.label}
              </a>
            </li>
          ))}
        </ul>
      </div>
    </aside>
  )
}
