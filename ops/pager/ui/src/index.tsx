import * as React from "react"
import { createRoot, type Root } from "react-dom/client"
import { renderToStaticMarkup } from "react-dom/server.browser"
import { Button } from "./components/button"
import { Badge } from "./components/badge"
import { Card } from "./components/card"
import { Input } from "./components/input"
import { Textarea } from "./components/textarea"
import { Table, TableHeader, TableRow, TableCell, TableHead } from "./components/table"
import { Tabs, TabsList, TabsTrigger } from "./components/tabs"
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger, DropdownMenuLabel } from "./components/dropdown-menu"
import { ChevronDown, Check } from "lucide-react"

export function panel(content: string, className = "") {
  return renderToStaticMarkup(<Card className={`panel gap-0 py-0 shadow-none ${className}`} dangerouslySetInnerHTML={{__html: content}} />)
}

export function badge(label: string, tone: string) {
  return renderToStaticMarkup(<Badge variant="secondary" className="status-pill" data-tone={tone}>{label}</Badge>)
}

const roots = new Map<HTMLElement, Root>()
function rootFor(node: HTMLElement) {
  let root = roots.get(node)
  if (!root) { root = createRoot(node); roots.set(node, root) }
  return root
}

export function pruneComponents() {
  for (const [node, root] of roots) {
    if (!node.isConnected) { root.unmount(); roots.delete(node) }
  }
}

type Item = { value: string; label: string; count?: number }
export function mountWorkspaceTabs(node: HTMLElement, items: Item[], active: string, onChange: (value: string) => void) {
  node.hidden = !items.length
  if (!items.length) {
    roots.get(node)?.render(null)
    return
  }
  rootFor(node).render(
    <Tabs value={active} onValueChange={onChange} className="pager-workspace-tabs">
      <TabsList variant="line" aria-label="Workspace sections">
        {items.map(item => <TabsTrigger key={item.value} value={item.value}>{item.label}</TabsTrigger>)}
      </TabsList>
    </Tabs>
  )
}

export function mountMoreTabs(node: HTMLElement, items: Item[], selected: string, onSelect: (value: string) => void) {
  const active = items.find(item => item.value === selected)
  rootFor(node).render(
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" className="pager-more-trigger" data-current={Boolean(active)}>
          {active?.label || "More"} <ChevronDown size={14} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="pager-more-menu">
        <DropdownMenuLabel>Additional records</DropdownMenuLabel>
        {items.map(item => <DropdownMenuItem key={item.value} onSelect={() => onSelect(item.value)}>
          <span className="pager-more-label">{item.label}</span>
          {item.count != null && <span className="pager-more-count">{item.count}</span>}
          {item.value === selected && <Check size={14} />}
        </DropdownMenuItem>)}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

// Reuse the registry components' classes and data slots on legacy,
// event-delegated workspace elements. Keep their IDs and event handlers.
function primitive(element: React.ReactElement, selector?: string) {
  const template = document.createElement("template")
  template.innerHTML = renderToStaticMarkup(element)
  const node = selector ? template.content.querySelector(selector) : template.content.firstElementChild
  return node ? { classes: Array.from(node.classList), slot: node.getAttribute("data-slot") } : null
}

const patterns = [
  [".button-primary", <Button size="sm" />],
  [".button-secondary", <Button variant="outline" size="sm" />],
  [".button-quiet,.icon-button,.chat-icon-button", <Button variant="ghost" size="sm" />],
  [".status-pill,.access-badge", <Badge variant="secondary" />],
  [".panel,.table-workspace,.view-section", <Card className="gap-0 py-0 shadow-none rounded-lg" />],
  ['input:not([type="checkbox"]):not([type="radio"])', <Input className="h-8 text-sm shadow-none" />],
  ["textarea", <Textarea className="text-sm shadow-none" />],
  ["table.data-table", <Table className="data-table" />, "table"],
  ["table.data-table thead", <TableHeader />, "thead"],
  ["table.data-table th", <TableHead />, "th"],
  ["table.data-table tbody tr", <TableRow />, "tr"],
  ["table.data-table td", <TableCell />, "td"],
] as const
let observer: MutationObserver | null = null
export function installPrimitives(root: HTMLElement) {
  if (observer) return
  const templates = patterns.map(([selector, element, child]) => [selector, primitive(element, child)] as const)
  function decorate(container: ParentNode) {
    for (const [selector, style] of templates) {
      if (!style) continue
      const nodes = [...(container instanceof Element && container.matches(selector) ? [container] : []), ...container.querySelectorAll(selector)]
      for (const node of nodes) {
        if (node.hasAttribute("data-slot")) continue
        node.classList.add(...style.classes)
        if (style.slot) node.setAttribute("data-slot", style.slot)
      }
    }
  }
  decorate(root)
  observer = new MutationObserver(records => {
    for (const record of records) for (const node of record.addedNodes) if (node instanceof Element) decorate(node)
  })
  observer.observe(root, { childList: true, subtree: true })
}
