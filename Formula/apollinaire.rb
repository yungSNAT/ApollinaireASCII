class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.8.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.8.0/apollinaire-v0.8.0-aarch64-apple-darwin.tar.gz"
      sha256 "8da6880833448c50e47ddbf2ef099af62986ab54adc68fbc4fe4844f21f5fc3f"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.8.0/apollinaire-v0.8.0-x86_64-apple-darwin.tar.gz"
      sha256 "cfa8def64ab45cbdb69258687f8a96fe6e30199f8051b1bc48d1edad96358dd0"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.8.0/apollinaire-v0.8.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "7a16bf8278c7afe0acf1c5590c761b3212cda6c19452f8c38f2fbe9530f28cf0"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.8.0/apollinaire-v0.8.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "66275aa3da28e98822fc923b72ba8d5590143ad6fe184a28b8e026ba8f82155b"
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
