import { Check, Coffee, Copy, CupSoda, Droplets, Heart, Utensils, Wine } from "lucide-react";
import { useState, type ReactNode } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { useAuth } from "@/lib/auth-context";

interface DonationTier {
  id: "water" | "coffee" | "juice" | "wine" | "meal" | "restaurant";
  priceLabel: string;
  pixKey: string;
  enTitle: string;
  enSubtitle: string;
  ptTitle: string;
  ptSubtitle: string;
  icon: ReactNode;
}

const DONATION_TIERS: DonationTier[] = [
  {
    id: "water",
    priceLabel: "R$ 2.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr1040553619053116304A279",
    enTitle: "Water",
    enSubtitle:
      "Water is a vital material for everything. Without water, we would not have a keyboard factory.",
    ptTitle: "Água",
    ptSubtitle:
      "Água é a matéria prima vital de tudo. Sem água, não teríamos fabricação de teclados mecânicos.",
    icon: <Droplets className="h-5 w-5 text-sky-500" />,
  },
  {
    id: "coffee",
    priceLabel: "R$ 5.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com52040000530398654045.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr1040553611954286304B113",
    enTitle: "Coffee",
    enSubtitle: "Coffee for the weak. More coffee for the strong. I WANT COFFEEEEEEE!",
    ptTitle: "Café",
    ptSubtitle: "Café para os fracos. Mais café ainda para os fortes. QUERO CAFEEEEEEÉ!",
    icon: <Coffee className="h-5 w-5 text-amber-600" />,
  },
  {
    id: "juice",
    priceLabel: "R$ 10.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com520400005303986540510.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr1040553612226516304F748",
    enTitle: "Juice",
    enSubtitle:
      "Thanks for the invite, but I'm not into alcohol. Honestly, I'd rather drink an orange juice.",
    ptTitle: "Suco",
    ptSubtitle:
      "Eu agradeço o convite, mas não sou chegado em bebida alcoólica. Eu prefiro um suco de laranja.",
    icon: <CupSoda className="h-5 w-5 text-orange-500" />,
  },
  {
    id: "wine",
    priceLabel: "R$ 15.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com520400005303986540515.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr10405536124494963042C5F",
    enTitle: "Wine",
    enSubtitle: "We all want to age like fine wine. 2 wine glasses for 2 talking mouths.",
    ptTitle: "Vinho",
    ptSubtitle: "Uma garrafa e duas taças para dois de nós conversarmos.",
    icon: <Wine className="h-5 w-5 text-rose-500" />,
  },
  {
    id: "meal",
    priceLabel: "R$ 25.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com520400005303986540525.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr10405536128946463046744",
    enTitle: "Breakfast",
    enSubtitle: "Burger? Salada? Sushi? Fish and Chips? Pizza? Pasta? I'm SO in!",
    ptTitle: "Almoço",
    ptSubtitle:
      "Strognoff, parmegiana de frango, bife acebolado, farofa de banana da terra. Miiim deeeeeeeeeeê, papai.",
    icon: <Utensils className="h-5 w-5 text-emerald-600" />,
  },
  {
    id: "restaurant",
    priceLabel: "R$ 50.00",
    pixKey:
      "00020126710014br.gov.bcb.pix013629b7e080-9dc3-40c7-ad5e-6d98ca82182c020930fev.com520400005303986540550.005802BR5924Luis Henrique da Silva B6008Brasilia62230519daqr1040553613076856304A164",
    enTitle: "Restaurant",
    enSubtitle:
      "Take her out to the restaurant to get `social credits` and create another transaction on 30fev.com",
    ptTitle: "Restaurante",
    ptSubtitle:
      "Chamar a crush ao restaurante para ganhar `social credits`, e criar mais uma transaçãozinha no 30fev.com",
    icon: <Heart className="h-5 w-5 text-pink-500" />,
  },
];

function isFinderCell(row: number, col: number, size: number): boolean | null {
  const inCorner = (r0: number, c0: number) => {
    const dr = row - r0;
    const dc = col - c0;
    if (dr < 0 || dr > 6 || dc < 0 || dc > 6) return null;
    if (dr === 0 || dr === 6 || dc === 0 || dc === 6) return true;
    if (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4) return true;
    return false;
  };
  return inCorner(0, 0) ?? inCorner(0, size - 7) ?? inCorner(size - 7, 0);
}

function buildDeterministicQrMatrix(payload: string, size = 21): boolean[][] {
  let seed = 2166136261;
  for (let i = 0; i < payload.length; i++) {
    seed ^= payload.charCodeAt(i);
    seed = Math.imul(seed, 16777619);
  }
  const rows: boolean[][] = [];
  for (let r = 0; r < size; r++) {
    const row: boolean[] = [];
    for (let c = 0; c < size; c++) {
      const finder = isFinderCell(r, c, size);
      if (finder !== null) {
        row.push(finder);
        continue;
      }
      const ch = payload.charCodeAt((r * size + c) % payload.length);
      seed ^= ch + r * 31 + c * 17;
      seed = Math.imul(seed, 16777619);
      row.push(((seed >>> 3) & 1) === 1);
    }
    rows.push(row);
  }
  return rows;
}

function DeterministicQrVisual({ payload }: { payload: string }) {
  const size = 21;
  const matrix = buildDeterministicQrMatrix(payload, size);

  return (
    <div className="inline-flex rounded-xl border border-border bg-white p-3 shadow-xs">
      <svg
        role="img"
        aria-label="PIX QR Code"
        viewBox={`0 0 ${size} ${size}`}
        className="h-44 w-44 text-slate-900"
      >
        <rect width={size} height={size} fill="white" />
        {matrix.map((row, r) =>
          row.map((filled, c) =>
            filled ? (
              <rect key={`${r}-${c}`} x={c} y={r} width={1} height={1} fill="currentColor" />
            ) : null,
          ),
        )}
      </svg>
    </div>
  );
}

export function DonationPage() {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const [selectedTier, setSelectedTier] = useState<DonationTier | null>(null);
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    if (!selectedTier) return;
    try {
      await navigator.clipboard?.writeText(selectedTier.pixKey);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-4 py-8 text-left">
      <div className="space-y-2">
        <h1 className="text-2xl font-bold tracking-tight">
          {isPt ? "Suporte a Nossa Causa" : "Support Our Cause"}
        </h1>
        <p className="max-w-3xl text-sm text-muted-foreground">
          {isPt
            ? "Sua doação nos ajuda a continuar com nossa missão de fornecer a melhor experiência possível para nossos usuários que desejam ter uma vida financeira mais tranquila. Escolha uma opção e contribue se puder!"
            : "Your donation helps us continue our mission to provide the best possible experience for our users who desire to have a smoother financial life. Choose an option and contribute if you can!"}
        </p>
      </div>

      <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {DONATION_TIERS.map((tier) => {
          const title = isPt ? tier.ptTitle : tier.enTitle;
          const subtitle = isPt ? tier.ptSubtitle : tier.enSubtitle;
          return (
            <Card key={tier.id} className="flex flex-col justify-between">
              <CardHeader className="space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    {tier.icon}
                    <CardTitle className="text-base">{title}</CardTitle>
                  </div>
                  <Badge variant="secondary">{tier.priceLabel}</Badge>
                </div>
                <p className="text-xs leading-relaxed text-muted-foreground">{subtitle}</p>
              </CardHeader>
              <CardContent>
                <Button
                  type="button"
                  className="w-full"
                  onClick={() => {
                    setCopied(false);
                    setSelectedTier(tier);
                  }}
                >
                  {isPt ? `Apoiar (${tier.priceLabel})` : `Contribute (${tier.priceLabel})`}
                </Button>
              </CardContent>
            </Card>
          );
        })}
      </section>

      <ModalDialog
        open={selectedTier !== null}
        title={isPt ? "Complete Sua Doação" : "Complete Your Donation"}
        onClose={() => {
          setSelectedTier(null);
          setCopied(false);
        }}
      >
        {selectedTier && (
          <div className="space-y-4 text-center">
            <p className="text-sm text-muted-foreground">
              {isPt ? "Você está doando:" : "You're donating:"}{" "}
              <strong className="text-foreground">
                {selectedTier.priceLabel} —{" "}
                {isPt ? selectedTier.ptTitle : selectedTier.enTitle}
              </strong>
            </p>

            <div className="flex justify-center">
              <DeterministicQrVisual payload={selectedTier.pixKey} />
            </div>

            <p className="text-xs text-muted-foreground">
              {isPt
                ? "Escaneie o QR Code ou copie a chave para doar"
                : "Scan QR Code or Copy Key to donate"}
            </p>

            <div className="flex items-center gap-2">
              <Input
                readOnly
                aria-label="PIX Copia e Cola"
                value={selectedTier.pixKey}
                className="font-mono text-xs"
              />
              <Button type="button" variant="outline" onClick={() => void handleCopy()}>
                {copied ? (
                  <>
                    <Check className="mr-1 h-4 w-4 text-emerald-600" />
                    {isPt ? "Copiado!" : "Copied!"}
                  </>
                ) : (
                  <>
                    <Copy className="mr-1 h-4 w-4" />
                    {isPt ? "Copiar" : "Copy"}
                  </>
                )}
              </Button>
            </div>

            <p className="text-xs font-medium text-emerald-600 dark:text-emerald-400">
              {isPt ? "Obrigado pela gentileza!" : "Thank you for your generosity!"}
            </p>
          </div>
        )}
      </ModalDialog>
    </main>
  );
}
