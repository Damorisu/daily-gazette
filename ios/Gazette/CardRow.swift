import SwiftUI

struct CardRow: View {
    let card: Card
    let onTag: (String) -> Void

    private var kindLabel: String {
        switch card.kind {
        case "paper": "논문"
        case "model": "모델"
        case "space": "스페이스"
        case "news": "뉴스"
        default: "글"
        }
    }

    private var kindColor: Color {
        switch card.kind {
        case "paper": .purple
        case "model", "space": .orange
        case "news": .blue
        default: .green
        }
    }

    private var published: String {
        Date(timeIntervalSince1970: TimeInterval(card.published)).formatted(.relative(presentation: .named))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(kindLabel)
                    .font(.caption2.weight(.semibold))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(kindColor.opacity(0.15), in: Capsule())
                    .foregroundStyle(kindColor)
                Text(card.sources.joined(separator: " · "))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(published)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Text(card.title)
                .font(.headline)
                .lineLimit(3)
            if let sentence = card.keySentence {
                Text(sentence)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(3)
            }
            HStack(spacing: 10) {
                ForEach(card.signals, id: \.self) { signal in
                    Text("\(signal.label) \(Int(signal.value))")
                }
                if card.storySize > 1 {
                    Label("같은 소식 \(card.storySize)곳", systemImage: "square.stack")
                }
                if card.exploration {
                    Text("탐색")
                }
                if card.saved {
                    Image(systemName: "bookmark.fill").foregroundStyle(.blue)
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            if !card.tags.isEmpty {
                HStack(spacing: 8) {
                    ForEach(card.tags, id: \.self) { tag in
                        Button("#\(tag)") { onTag(tag) }
                            .buttonStyle(.borderless)
                            .font(.caption)
                    }
                }
                .lineLimit(1)
            }
        }
        .padding(.vertical, 4)
    }
}
