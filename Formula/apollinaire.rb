class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.5.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.5.0/apollinaire-v0.5.0-aarch64-apple-darwin.tar.gz"
      sha256 "6374fefd56f2835bafb3e8b96489c570f0b49e41ec70b7c1e58be3e53f040ae5"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.5.0/apollinaire-v0.5.0-x86_64-apple-darwin.tar.gz"
      sha256 "db6f6744f7375da95ba2933addfca13f2f29562d88167f2de04b6f92686dfd5b"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.5.0/apollinaire-v0.5.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "3f2995722e8891b9813c1b28034868dfcd07dbfe48bf70d6a95d253528c64532"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.5.0/apollinaire-v0.5.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "225dd4e878e21597615efac6a4319a164c4e8e86499819b9f5f6c506f62ecf4a"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
