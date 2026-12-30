// SPDX-License-Identifier: GPL-3.0-or-later
// A WooCommerce store on one site: how it did over a period, what runs low, and
// its products with their prices and stock, changed as a job (plan Phase 7).
import { Blocked } from "../components/blocked";
import { Empty, Skeleton, toast } from "../components/feedback";
import { Page, Toolbar } from "../components/page";
import { SearchInput, Select } from "../components/controls";
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "../core";
import "../styles/screens/store.css";
import { api, contentBlocked, hasTool, type Action, type Product, type ProductQuery, type Products, type Site, type StoreOverview } from "../api";
import { Button, Glyph, Status } from "../components/ui";
import { SiteTile } from "../components/SiteTile";
import { Sheet } from "../components/Sheet";
import type { PlanRow } from "../components/JobSheet";
import { money } from "./Clients";
import { range } from "../format";

const PERIODS: [number, string][] = [
  [7, "7 days"],
  [30, "30 days"],
  [90, "90 days"],
];
const STOCK: Record<string, string> = { instock: "In stock", outofstock: "Out of stock", onbackorder: "On backorder" };
/** An order status in words, and its colour in the split bar. */
const ORDER: Record<string, [string, string]> = {
  completed: ["completed", "k-up"],
  processing: ["to send", "k-sign"],
  "on-hold": ["on hold", "k-plugin"],
  pending: ["waiting for payment", "k-off"],
  refunded: ["refunded", "k-down"],
  cancelled: ["cancelled", "k-off"],
  failed: ["failed", "k-down"],
};
const STATUS: Record<string, string> = { publish: "Published", draft: "Draft", pending: "Pending review", private: "Private" };

/** WooCommerce's "12.50" in the store's currency; "" is "not set". */
export function price(p: string, currency: string): string {
  const n = Number(p);
  return p === "" || Number.isNaN(n) ? "not set" : money(Math.round(n * 100), currency || "USD");
}

/** The change a form asks for, or why it can't be made. Only fields that differ are sent. */
export function productChange(p: Product, regular: string, sale: string, stock: string): Action | string {
  const num = /^\d{1,9}(\.\d{1,4})?$/;
  const r = regular.trim();
  const sp = sale.trim();
  const st = stock.trim();
  if (!num.test(r)) return "Write the price as a number, like 12.50.";
  if (sp !== "" && !num.test(sp)) return "Write the sale price as a number, like 9.99, or leave it empty.";
  if (sp !== "" && Number(sp) >= Number(r)) return "The sale price has to be lower than the price.";
  if (st !== "" && !/^-?\d{1,9}$/.test(st)) return "Write the stock as a whole number.";
  const a: Action = { do: "update_product", product_id: p.id, name: p.name };
  if (r !== p.regular_price) a.regular_price = r;
  if (sp !== p.sale_price) a.sale_price = sp;
  if (st !== "" && Number(st) !== p.stock_quantity) a.stock_quantity = Number(st);
  if (a.regular_price === undefined && a.sale_price === undefined && a.stock_quantity === undefined) return "Nothing changed yet.";
  return a;
}

const shop = (s: Site) => hasTool(s, "list-products");

type Props = { sites: Site[]; onPlan: (title: string, rows: PlanRow[], start?: "plan" | "confirm" | "run") => void };

export function Store({ sites, onPlan }: Props) {
  const [siteId, setSiteId] = useState<number | null>(() => (sites.find(shop) ?? sites[0])?.id ?? null);
  const site = sites.find((s) => s.id === siteId) ?? sites.find(shop) ?? null;
  const [days, setDays] = useState(30);
  const [overview, setOverview] = useState<StoreOverview | null>(null);
  const [list, setList] = useState<Products | null>(null);
  const [query, setQuery] = useState<ProductQuery>({});
  const [typed, setTyped] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Product | null>(null);
  const [round, setRound] = useState(0);

  const can = !!site && !site.sign_in_again && shop(site);
  // Only the newest request's answer is shown: a slow site's products must never appear
  // under another site, where a change would go to that site's product with the same id.
  const asked = useRef(0);
  const shown = useRef(false);
  shown.current = !!overview;
  const load = useCallback(async () => {
    const n = ++asked.current;
    if (!site || !can) return;
    setError(null);
    try {
      const [o, p] = await Promise.all([api.storeOverview(site.id, days), api.products(site.id, query)]);
      if (n !== asked.current) return;
      setOverview(o);
      setList(p);
    } catch (e) {
      // With numbers on screen, a failed refresh floats as a toast so the table doesn't move.
      if (n === asked.current) shown.current ? toast(String(e), { tone: "danger" }) : setError(String(e));
    }
  }, [site?.id, can, days, query, round]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    load();
  }, [load]);
  // The list follows the search box as you type, once typing pauses.
  useEffect(() => {
    const t = setTimeout(() => setQuery((q) => ((q.search ?? "") === typed.trim() ? q : { ...q, search: typed.trim() || undefined, page: 1 })), 300);
    return () => clearTimeout(t);
  }, [typed]);
  // A product change ran: read the store again.
  useEffect(() => {
    const un = listen("jobs-changed", () => setRound((r) => r + 1));
    return () => {
      un.then((f) => f());
    };
  }, []);

  if (sites.length === 0) {
    return (
      <Empty picture="sites" title="No sites yet">
        <p>Add a site with WooCommerce and Classic Monks on Sites, then its store shows here.</p>
      </Empty>
    );
  }

  const cur = list?.currency || overview?.currency || "USD";
  const low = new Set(overview?.low_stock.map((l) => l.id));
  const orders = Object.entries(overview?.by_status ?? {}).filter(([, n]) => n > 0);
  const word = (s: string) => ORDER[s] ?? [s, "k-off"];
  return (
    <Page className="store">
      <Toolbar>
        <label className="row">
          <span className="label">Site</span>
          <Select
            className="input sm"
            aria-label="Site"
            value={site?.id ?? ""}
            onChange={(e) => {
              setSiteId(Number(e.target.value));
              setOverview(null);
              setList(null);
            }}
          >
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                <SiteTile site={s} size="sm" />
                {s.name}
                {s.sign_in_again ? " (not available)" : shop(s) ? "" : " (no store)"}
              </option>
            ))}
          </Select>
        </label>
        {can && (
          <div className="segmented inline" role="group" aria-label="Period">
            {PERIODS.map(([d, l]) => (
              <button key={d} type="button" aria-pressed={d === days} onClick={() => setDays(d)}>
                {l}
              </button>
            ))}
          </div>
        )}
      </Toolbar>
      {site?.sign_in_again ? (
        <section className="card">
          <Blocked site={site} reason={contentBlocked(site)!} />
        </section>
      ) : !can || !site ? (
        <section className="card">
          <Empty title={`${site?.name ?? "This site"} has no store WP Sites HQ can read`}>
            <p>It needs WooCommerce and Classic Monks Pro with the store tools. Update Classic Monks on the site, then check it again on Sites.</p>
          </Empty>
        </section>
      ) : (
        <>
          {error && <p className="alert danger">{error}</p>}
          <section className="card" aria-labelledby="store-sales">
            <div className="card-head">
              <h2 id="store-sales">
                Orders and revenue on {site.name}, last {days} days
              </h2>
              {overview && (
                <span className="dim">{range(overview.from, overview.to)}</span>
              )}
            </div>
            {overview ? (
              <div className="card-body sales">
                <div className="sales-nums">
                  <div>
                    <span className="label">Revenue</span>
                    <p className="stat-n">
                      <strong>{price(overview.revenue, overview.currency)}</strong>
                    </p>
                  </div>
                  <div className="row">
                    <div>
                      <span className="label">Paid orders</span>
                      <p className="stat-n sm">
                        <strong>{overview.orders}</strong>
                      </p>
                    </div>
                    <div>
                      <span className="label">Average order</span>
                      <p className="stat-n sm">
                        <strong>{price(overview.average_order, overview.currency)}</strong>
                      </p>
                    </div>
                  </div>
                </div>
                <div className="sales-side">
                  <span className="label">Orders by status</span>
                  {orders.length > 0 ? (
                    <>
                      <div className="mix" role="img" aria-label={orders.map(([s, n]) => `${n} ${word(s)[0]}`).join(", ")}>
                        {orders.map(([s, n]) => (
                          <i key={s} className={word(s)[1]} style={{ flex: n }} />
                        ))}
                      </div>
                      <ul className="mix-key">
                        {orders.map(([s, n]) => (
                          <li key={s} className={word(s)[1]}>
                            <i aria-hidden="true" />
                            <b>{n}</b> {word(s)[0]}
                          </li>
                        ))}
                      </ul>
                    </>
                  ) : (
                    <p className="dim">No orders in this period.</p>
                  )}
                  <div className="sales-now">
                    {!orders.some(([s]) => s === "processing") && (
                      <p>
                        <b className={overview.processing ? "warn-n" : undefined}>{overview.processing}</b> to send now
                      </p>
                    )}
                    <p>
                      <b className={overview.out_of_stock ? "danger-n" : undefined}>{overview.out_of_stock}</b> out of stock
                    </p>
                  </div>
                  {overview.low_stock.length > 0 && (
                    <p className="callout warning">
                      <Glyph name="alert" />
                      <span>Running low: {overview.low_stock.map((l) => `${l.name} (${l.stock_quantity} left)`).join(", ")}</span>
                    </p>
                  )}
                </div>
              </div>
            ) : (
              !error && <Skeleton label="Reading the store" />
            )}
            {overview && <p className="card-foot dim">Revenue counts paid orders, less refunds.</p>}
          </section>
          <section className="card" aria-labelledby="store-products">
            <form
              className="card-head"
              role="search"
              aria-label="Find products"
              onSubmit={(e) => {
                e.preventDefault();
                setQuery({ ...query, search: typed.trim() || undefined, page: 1 });
              }}
            >
              <h2 id="store-products">Products</h2>
              <SearchInput className="sm" aria-label="Search products" placeholder="Search products" value={typed} onChange={(e) => setTyped(e.target.value)} />
              <label className="row pick">
                <span>Stock</span>
                <Select
                  className="input sm"
                  aria-label="Stock"
                  value={query.stock_status ?? ""}
                  onChange={(e) => setQuery({ ...query, stock_status: e.target.value || undefined, page: 1 })}
                >
                  <option value="">Any</option>
                  {Object.entries(STOCK).map(([v, l]) => (
                    <option key={v} value={v}>
                      {l}
                    </option>
                  ))}
                </Select>
              </label>
            </form>
            {list && list.products.length === 0 && <Empty small title="No products match" />}
            {list && list.products.length > 0 && (
              <table className="t" aria-label="Products" aria-describedby="products-legend">
                <colgroup>
                  <col className="c-fill" />
                  <col className="c-text" />
                  <col className="c-wide" />
                  <col className="c-status" />
                  <col className="c-act-lg" />
                </colgroup>
                <thead>
                  <tr>
                    <th scope="col">Product</th>
                    <th scope="col" className="r">
                      Price
                    </th>
                    <th scope="col" className="r">
                      Stock
                    </th>
                    <th scope="col">Status</th>
                    <th scope="col" className="act">
                      <span className="sr-only">Actions</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {list.products.map((p, i) => {
                    const isLow = low.has(p.id);
                    const out = p.stock_status === "outofstock";
                    const counted = p.manage_stock && p.stock_quantity != null;
                    return (
                      <tr key={p.id}>
                        <td data-tip={p.name}>
                          <div className="site">
                            <span className={`pthumb t${i % 3}`} aria-hidden="true">
                              <Glyph name="image" />
                            </span>
                            <span>
                              <b>{p.name}</b>
                              <small>{p.sku ? `SKU ${p.sku}` : "No SKU"}</small>
                            </span>
                          </div>
                        </td>
                        <td className="r m">
                          {p.sale_price ? (
                            <>
                              <s className="dim">{price(p.regular_price, cur)}</s> {price(p.sale_price, cur)}
                            </>
                          ) : (
                            price(p.regular_price || p.price, cur)
                          )}
                        </td>
                        <td className="r">
                          <span className="row nowrap stock">
                            {out || p.stock_status === "onbackorder" ? (
                              <Status pill tone={out ? "danger" : "warning"}>{STOCK[p.stock_status]}</Status>
                            ) : isLow ? (
                              <Status pill tone="warning">Low</Status>
                            ) : (
                              <Status pill tone="ok">{STOCK[p.stock_status] ?? p.stock_status}</Status>
                            )}
                            {counted && <span className="m">{p.stock_quantity}</span>}
                          </span>
                        </td>
                        <td className="dim">{STATUS[p.status] ?? p.status}</td>
                        <td className="act">
                          {p.type === "simple" || p.type === "external" ? (
                            <Button small aria-label={`Change price or stock of ${p.name}`} data-tip="Change price or stock" onClick={() => setEditing(p)}>
                              Change
                              <Glyph name="edit" />
                            </Button>
                          ) : (
                            <Button
                              small
                              className="ghost"
                              aria-label={`Change ${p.name} in WordPress on ${site.name}`}
                              data-tip="Products with options are changed in WordPress"
                              onClick={() => api.openLink(`${site.url.replace(/\/$/, "")}/wp-admin/post.php?post=${p.id}&action=edit`, site.id).catch((e) => toast(String(e), { tone: "danger" }))}
                            >
                              In WordPress
                              <Glyph name="external" />
                            </Button>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
            {list && list.products.length > 0 && (
              <div className="card-foot">
                <span className="dim grow" id="products-legend">
                  Struck-through prices are the regular price during a sale. Products with options are changed in WordPress on the site.
                </span>
                {list.pages > 1 && (
                  <>
                    <Button small disabled={(query.page ?? 1) <= 1} onClick={() => setQuery({ ...query, page: (query.page ?? 1) - 1 })}>
                      Newer
                    </Button>
                    <span className="dim">
                      Page {query.page ?? 1} of {list.pages}, {list.total} products
                    </span>
                    <Button small disabled={(query.page ?? 1) >= list.pages} onClick={() => setQuery({ ...query, page: (query.page ?? 1) + 1 })}>
                      Older
                    </Button>
                  </>
                )}
              </div>
            )}
          </section>
        </>
      )}
      {editing && site && (
        <ProductSheet
          product={editing}
          site={site}
          thumb={`t${list ? Math.max(0, list.products.indexOf(editing)) % 3 : 0}`}
          currency={cur}
          onClose={() => setEditing(null)}
          onPlan={(a) => {
            setEditing(null);
            onPlan(`Change ${editing.name}`, [{ change: { site_id: site.id, action: a }, site: site.name, label: label(a) }], "run");
          }}
        />
      )}
    </Page>
  );
}

/** As the core labels it in the job list. */
export function label(a: Action): string {
  if (a.do !== "update_product") return "";
  const what = [
    a.regular_price !== undefined && `price ${a.regular_price}`,
    a.sale_price !== undefined && (a.sale_price === "" ? "no sale price" : `sale price ${a.sale_price}`),
    a.stock_quantity !== undefined && `stock ${a.stock_quantity}`,
  ].filter(Boolean);
  return `Change “${a.name}”: ${what.join(", ")}`;
}

type SheetProps = { product: Product; site: Site; thumb: string; currency: string; onClose: () => void; onPlan: (a: Action) => void };

function ProductSheet({ product, site, thumb, currency, onClose, onPlan }: SheetProps) {
  const [regular, setRegular] = useState(product.regular_price || product.price);
  const [sale, setSale] = useState(product.sale_price);
  const [stock, setStock] = useState(product.stock_quantity == null ? "" : String(product.stock_quantity));
  const change = productChange(product, regular, sale, stock);
  // Which field a problem is about, so it shows under that field.
  const bad = typeof change === "string" && change !== "Nothing changed yet." ? change : null;
  const on = bad && (/sale price/.test(bad) ? "sale" : /stock/.test(bad) ? "stock" : "regular");
  const err = (f: string) => (on === f ? { "aria-invalid": true, "aria-describedby": "prod-err" } : {});
  const errLine = (f: string) => on === f && <small className="err" id="prod-err">{bad}</small>;
  const footer = (
    <>
      <Button onClick={onClose}>Close without saving</Button>
      <Button kind="primary" arrow disabled={typeof change === "string"} onClick={() => typeof change !== "string" && onPlan(change)}>
        {`Change ${product.name}`}
      </Button>
    </>
  );
  return (
    <Sheet
      dialog
      title={`Change ${product.name}`}
      icon={
        <span className={`pthumb lg ${thumb}`} aria-hidden="true">
          <Glyph name="image" />
        </span>
      }
      intro={
        <span className="mono meta">
          {site.name}
          {product.sku ? ` · SKU ${product.sku}` : ""} · prices in {currency}
        </span>
      }
      onClose={onClose}
      footer={footer}
    >
      <div className="g2 prodf">
        <label className="field">
          <span>Price</span>
          <input className="input m" inputMode="decimal" value={regular} onChange={(e) => setRegular(e.target.value)} {...err("regular")} />
          {errLine("regular")}
        </label>
        <label className="field">
          <span>Sale price</span>
          <input className="input m" inputMode="decimal" value={sale} onChange={(e) => setSale(e.target.value)} {...err("sale")} />
          <small>Leave it empty for no sale.</small>
          {errLine("sale")}
        </label>
      </div>
      <label className="field">
        <span>Stock</span>
        <input className="input m" inputMode="numeric" value={stock} onChange={(e) => setStock(e.target.value)} {...err("stock")} />
        <small>
          {product.manage_stock
            ? `How many the store has.${product.stock_quantity != null ? ` Now ${product.stock_quantity}.` : ""}`
            : "The store doesn't count this product yet. A number turns counting on."}
        </small>
        {errLine("stock")}
      </label>
      <p className="dim" role="status">
        {typeof change === "string" ? (bad ? "" : change) : label(change)}
      </p>
    </Sheet>
  );
}
